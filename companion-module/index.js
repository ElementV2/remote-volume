import { InstanceBase, InstanceStatus } from '@companion-module/base'
import { ConfigFields } from './config.js'
import { getActionDefinitions } from './actions.js'
import { variables } from './variables.js'
import { getFeedbackDefinitions } from './feedbacks.js'
import { getPresets } from './presets.js'
import WebSocket from 'ws'
import { AppRegistry, appActionMessage, appVariableDefinitions, appVariableValues } from './apps.js'

// A PC that is switched off or unplugged never closes the connection, so it is pinged: one that
// misses a pong is dropped (and reconnected) within two intervals instead of minutes.
const HEARTBEAT_MS = 5000
const CONNECT_TIMEOUT_MS = 3000
const RECONNECT_MIN_MS = 500
const RECONNECT_MAX_MS = 5000

export const UpgradeScripts = []

export default class RemoteVolumeInstance extends InstanceBase {
	isInitialized = false
	ws = null
	reconnectTimer = null
	heartbeatTimer = null
	reconnectDelay = RECONNECT_MIN_MS
	lastError = undefined

	async init(config) {
		this.config = config
		this.muted = null
		this.volume = null
		this.appRegistry = new AppRegistry()
		this.appDefinitionsKey = undefined
		this.refreshApps()
		this.isInitialized = true
		this.connect()
	}

	async destroy() {
		this.isInitialized = false
		clearTimeout(this.appRefreshTimer)
		this.disconnect()
	}

	async configUpdated(config) {
		this.config = config
		this.reconnectDelay = RECONNECT_MIN_MS
		this.connect()
	}

	disconnect() {
		clearTimeout(this.reconnectTimer)
		clearInterval(this.heartbeatTimer)
		this.reconnectTimer = null
		this.heartbeatTimer = null
		const ws = this.ws
		this.ws = null
		if (ws) {
			ws.removeAllListeners()
			ws.on('error', () => {}) // a late error from the old socket must not crash the module
			ws.terminate()
		}
	}

	scheduleReconnect() {
		if (!this.isInitialized || !this.config.reconnect || this.reconnectTimer) return
		this.reconnectTimer = setTimeout(() => {
			this.reconnectTimer = null
			this.connect()
		}, this.reconnectDelay)
		this.reconnectDelay = Math.min(this.reconnectDelay * 2, RECONNECT_MAX_MS)
	}

	connect() {
		this.disconnect()
		const host = String(this.config.targetIp ?? '').trim()
		const port = Number(this.config.targetPort) || 2501
		if (!host) {
			this.updateStatus(InstanceStatus.BadConfig, 'Target IP is missing')
			return
		}

		this.updateStatus(InstanceStatus.Connecting)
		const ws = new WebSocket(`ws://${host}:${port}`, { handshakeTimeout: CONNECT_TIMEOUT_MS })
		this.ws = ws
		let alive = true

		ws.on('open', () => {
			if (ws !== this.ws) return
			this.updateStatus(InstanceStatus.Ok)
			if (this.lastError) this.log('info', `Connected to Remote Volume at ${host}:${port}`)
			this.lastError = undefined
			this.reconnectDelay = RECONNECT_MIN_MS
			this.heartbeatTimer = setInterval(() => {
				if (!alive) {
					this.log('warn', 'Remote Volume stopped answering; reconnecting')
					ws.terminate()
					return
				}
				alive = false
				ws.ping()
			}, HEARTBEAT_MS)
		})

		ws.on('pong', () => {
			alive = true
		})

		ws.on('message', (data) => {
			if (ws !== this.ws) return
			alive = true
			this.messageReceived(data.toString())
		})

		ws.on('error', (error) => {
			if (ws !== this.ws) return
			// Logged once per distinct error, not on every reconnect attempt.
			if (error.message !== this.lastError) {
				this.lastError = error.message
				this.log('error', `Remote Volume at ${host}:${port}: ${error.message}`)
			}
			this.updateStatus(InstanceStatus.ConnectionFailure, error.message)
		})

		ws.on('close', (code) => {
			if (ws !== this.ws) return
			clearInterval(this.heartbeatTimer)
			this.heartbeatTimer = null
			if (!this.lastError) this.updateStatus(InstanceStatus.Disconnected, `Connection closed (code ${code})`)
			// No app is known to be running until Remote Volume sends its list again on reconnect.
			// Known apps keep their variables and buttons.
			if (this.isInitialized) this.updateApps([])
			this.scheduleReconnect()
		})
	}

	setVolume(vol) {
		this.send({ action: 'setVolume', value: vol })
	}

	increaseVolume(vol) {
		this.send({ action: 'increaseVolume', value: vol })
	}

	decreaseVolume(vol) {
		this.send({ action: 'decreaseVolume', value: vol })
	}

	mute() {
		this.send({ action: 'mute' })
	}

	unmute() {
		this.send({ action: 'unmute' })
	}

	toggleMute() {
		this.send({ action: 'toggleMute' })
	}

	getState() {
		this.send({ action: 'getState' })
	}

	getApps() {
		this.send({ action: 'getApps' })
	}

	sendAppAction(action, app, value) {
		const message = appActionMessage(action, app, value)
		if (!message.app) {
			this.log('warn', `${action}: no app selected`)
			return
		}
		this.send(message)
	}

	send(message) {
		if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
			this.log('warn', `Not connected, could not send ${message.action}`)
			return
		}
		this.ws.send(JSON.stringify(message))
	}

	// Stores the full app list sent by Remote Volume.
	updateApps(list) {
		this.appRegistry.setLive(list)
		this.refreshApps()
	}

	// Remembers an app named in an action or feedback, so its variables exist before it first
	// plays audio. Called from subscribe, which Companion runs for every action and feedback at
	// startup, so the rebuild is batched.
	rememberApp(name) {
		if (!this.appRegistry.remember(name)) return
		clearTimeout(this.appRefreshTimer)
		this.appRefreshTimer = setTimeout(() => {
			if (this.isInitialized) this.refreshApps()
		}, 50)
	}

	// Action, feedback, preset and variable definitions are only rebuilt when an app is added or
	// starts or stops running, not on every volume or mute change.
	refreshApps() {
		const entries = this.appRegistry.entries
		const key = this.appRegistry.definitionsKey()
		if (key !== this.appDefinitionsKey) {
			this.appDefinitionsKey = key
			this.setActionDefinitions(getActionDefinitions(this))
			this.setFeedbackDefinitions(getFeedbackDefinitions(this))
			const { structure, presets } = getPresets(this)
			this.setPresetDefinitions(structure, presets)
			this.setVariableDefinitions({ ...variables, ...appVariableDefinitions(entries) })
		}
		this.setVariableValues(appVariableValues(entries))
		this.checkFeedbacks('app_muted', 'app_running')
	}

	parseStateObject(data) {
		if (!data || typeof data !== 'object') return
		if (data.response && typeof data.response === 'object' && 'error' in data.response) {
			this.log('warn', `Remote Volume ${data.action ?? 'request'} failed: ${data.response.error}`)
		}
		if (Array.isArray(data.apps)) {
			this.updateApps(data.apps)
		}
		const values = {}
		if ('muted' in data) values.muted = this.muted = data.muted
		if ('volume' in data) values.volume = this.volume = data.volume
		if ('outputDevice' in data) values.output_audio_device_name = this.outputDevice = data.outputDevice
		if (Object.keys(values).length) {
			this.setVariableValues(values)
			this.checkFeedbacks('muted')
		}
	}

	messageReceived(text) {
		if (!text.trim()) return
		try {
			this.parseStateObject(JSON.parse(text))
		} catch {
			this.log('debug', `Ignored a message that is not JSON: ${text.slice(0, 200)}`)
		}
	}

	getConfigFields() {
		return ConfigFields
	}
}
