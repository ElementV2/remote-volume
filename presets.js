import { combineRgb } from '@companion-module/base'

// Colours shared by every preset: dark keys, white text, red when muted, green while active.
const BLACK = combineRgb(0, 0, 0)
const DARK = combineRgb(28, 28, 30)
const WHITE = combineRgb(255, 255, 255)
const GREY = combineRgb(142, 142, 147)
const RED = combineRgb(255, 59, 48)
const BLUE = combineRgb(10, 132, 255)
const GREEN = combineRgb(48, 209, 88)

const STEPS = [1, 5, 10]
const LEVELS = [0, 25, 50, 75, 100]

function button(category, name, text, actions, { feedbacks = [], size = '14', bgcolor = DARK, color = WHITE } = {}) {
	return {
		category,
		name,
		type: 'button',
		style: { text, size, bgcolor, color },
		steps: [{ down: actions, up: [] }],
		feedbacks,
	}
}

// A Stream Deck + dial (or any rotary encoder): turn for ±step, press for mute.
function rotary(category, name, text, { left, right, press, feedbacks = [] }) {
	return {
		category,
		name,
		type: 'button',
		options: { rotaryActions: true },
		style: { text, size: '14', bgcolor: DARK, color: WHITE },
		steps: [{ down: press, up: [], rotate_left: left, rotate_right: right }],
		feedbacks,
	}
}

export function getPresetDefinitions(self) {
	const presets = {}
	const add = (id, preset) => (presets[id] = preset)
	const volume = `$(${self.label}:volume)`
	const masterMuted = (text) => ({
		feedbackId: 'muted',
		options: {},
		style: { text, bgcolor: RED, color: WHITE },
	})

	// --- Master volume ---
	const master = 'Master volume'
	for (const step of STEPS) {
		add(`master_up_${step}`, button(master, `+${step}%`, `VOL\n+${step}\n${volume}%`, [{ actionId: 'increaseVolume', options: { volume: step } }]))
		add(`master_down_${step}`, button(master, `-${step}%`, `VOL\n-${step}\n${volume}%`, [{ actionId: 'decreaseVolume', options: { volume: step } }]))
	}
	for (const level of LEVELS) {
		add(`master_set_${level}`, button(master, `Set ${level}%`, `VOL\n${level}%`, [{ actionId: 'set_volume', options: { volume: level } }], { bgcolor: BLACK }))
	}
	add(
		'master_mute',
		button(master, 'Toggle mute', `VOL\n${volume}%`, [{ actionId: 'mute', options: { mute: 'toggle' } }], {
			feedbacks: [masterMuted('VOL\nMUTE')],
			bgcolor: combineRgb(20, 60, 30),
		})
	)
	add(
		'master_display',
		button(master, 'Volume display', `$(${self.label}:output_audio_device_name)\n${volume}%`, [{ actionId: 'getState', options: {} }], {
			size: 'auto',
			bgcolor: BLACK,
			color: GREY,
			feedbacks: [masterMuted(`$(${self.label}:output_audio_device_name)\nMUTE`)],
		})
	)

	// --- Master volume on a dial ---
	for (const step of [1, 2, 5]) {
		add(
			`master_dial_${step}`,
			rotary('Master volume (dial)', `Dial ±${step}%`, `VOL ±${step}\n${volume}%`, {
				left: [{ actionId: 'decreaseVolume', options: { volume: step } }],
				right: [{ actionId: 'increaseVolume', options: { volume: step } }],
				press: [{ actionId: 'mute', options: { mute: 'toggle' } }],
				feedbacks: [masterMuted(`VOL ±${step}\nMUTE`)],
			})
		)
	}

	add(
		'apps_refresh',
		button('Apps', 'Refresh app list', 'Refresh\napps', [{ actionId: 'getApps', options: {} }], { bgcolor: BLACK, color: BLUE })
	)

	// --- One category per app. Until an app is known, an example set for Spotify is shown;
	// its app option can be changed after placing it. ---
	const known = self.appRegistry.entries
	const apps = known.length ? known : [{ name: 'spotify', title: 'Spotify', variableId: 'spotify' }]
	for (const app of apps) Object.assign(presets, getAppPresets(self, app))

	return presets
}

function getAppPresets(self, app) {
	const presets = {}
	const id = app.variableId
	const label = app.title
	const category = `App: ${label}`
	const volume = `$(${self.label}:app_${id}_volume)`
	const target = { app: app.name, app_text: '' }
	const muted = (text) => ({
		feedbackId: 'app_muted',
		options: target,
		style: { text, bgcolor: RED, color: WHITE },
	})
	const notRunning = (text) => ({
		feedbackId: 'app_running',
		options: target,
		isInverted: true,
		style: { text, color: GREY },
	})

	for (const step of STEPS) {
		presets[`app_${id}_up_${step}`] = button(category, `${label} +${step}%`, `${label}\n+${step}\n${volume}%`, [
			{ actionId: 'app_increase_volume', options: { ...target, volume: step } },
		])
		presets[`app_${id}_down_${step}`] = button(category, `${label} -${step}%`, `${label}\n-${step}\n${volume}%`, [
			{ actionId: 'app_decrease_volume', options: { ...target, volume: step } },
		])
	}
	for (const level of LEVELS) {
		presets[`app_${id}_set_${level}`] = button(
			category,
			`${label} ${level}%`,
			`${label}\n${level}%`,
			[{ actionId: 'app_set_volume', options: { ...target, volume: level } }],
			{ bgcolor: BLACK }
		)
	}
	presets[`app_${id}_mute`] = button(category, `${label} toggle mute`, `${label}\n${volume}%`, [{ actionId: 'app_mute', options: { ...target, mute: 'toggle' } }], {
		bgcolor: combineRgb(20, 60, 30),
		feedbacks: [notRunning(`${label}\noff`), muted(`${label}\nMUTE`)],
	})
	presets[`app_${id}_status`] = button(category, `${label} status`, `${label}\n${volume}%`, [], {
		bgcolor: BLACK,
		feedbacks: [
			{ feedbackId: 'app_running', options: target, style: { color: GREEN } },
			notRunning(`${label}\noff`),
			muted(`${label}\nMUTE`),
		],
	})
	for (const step of [1, 2, 5]) {
		presets[`app_${id}_dial_${step}`] = rotary(category, `${label} dial ±${step}%`, `${label} ±${step}\n${volume}%`, {
			left: [{ actionId: 'app_decrease_volume', options: { ...target, volume: step } }],
			right: [{ actionId: 'app_increase_volume', options: { ...target, volume: step } }],
			press: [{ actionId: 'app_mute', options: { ...target, mute: 'toggle' } }],
			feedbacks: [notRunning(`${label}\noff`), muted(`${label} ±${step}\nMUTE`)],
		})
	}
	return presets
}
