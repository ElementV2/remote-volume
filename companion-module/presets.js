import { appVariableId } from './apps.js'
import { findIcon } from './icons.js'
import { ICONS, MUTE_BADGE } from './icons.generated.js'

const STEPS = [1, 5, 10]
const DIAL_STEPS = [1, 2, 5]
const LEVELS = [0, 25, 50, 75, 100]
// The catalogue only offers the essentials; the full set appears once the app is known.
const CATALOGUE_STEP = 5

// Companion colour number: RGB, plus inverted alpha in the top byte.
const rgb = (r, g, b, alpha = 1) => ((r << 16) | (g << 8) | b) + Math.round(255 * (1 - alpha)) * 0x1000000
const hex = (color, alpha = 1) => {
	const value = parseInt(color.slice(1), 16)
	return rgb(value >> 16, (value >> 8) & 0xff, value & 0xff, alpha)
}
const expression = (value) => ({ isExpression: true, value })

const BACKGROUND = rgb(11, 11, 15)
const WHITE = rgb(255, 255, 255)
const GREY = rgb(130, 132, 142)
const RED = rgb(255, 59, 48)

const frame = (x, y, width, height) => ({ x, y, width, height })
const background = () => ({ type: 'box', id: 'background', name: 'Background', color: BACKGROUND })
const label = (id, name, text, properties) => ({
	type: 'text',
	id,
	name,
	text,
	color: WHITE,
	weight: 'bold',
	fontsizeAllowShrink: true,
	...properties,
})

function layered(name, elements, step) {
	return {
		type: 'layered',
		name,
		canvas: { decoration: 'none' },
		elements,
		feedbacks: [],
		steps: [{ down: [], up: [], ...step }],
	}
}

// What a strip of keys controls: the master volume, or one app.
function masterSource(self) {
	return {
		id: 'master',
		title: 'Master volume',
		icon: { key: 'master', ...ICONS.master },
		volume: `$(${self.label}:volume)`,
		muted: `($(${self.label}:muted) == true)`,
		running: 'true',
		action: (kind, value) =>
			({
				mute: { actionId: 'mute', options: { mute: 'toggle' } },
				up: { actionId: 'increaseVolume', options: { volume: value } },
				down: { actionId: 'decreaseVolume', options: { volume: value } },
				set: { actionId: 'set_volume', options: { volume: value } },
			})[kind],
	}
}

function appSource(self, id, app) {
	const variable = `${self.label}:app_${app.variableId}`
	const target = { app: app.name, app_text: '' }
	return {
		id,
		title: app.title,
		icon: findIcon(app.name, app.title),
		volume: `$(${variable}_volume)`,
		muted: `($(${variable}_muted) == true)`,
		running: `($(${variable}_running) == true)`,
		action: (kind, value) =>
			({
				mute: { actionId: 'app_mute', options: { ...target, mute: 'toggle' } },
				up: { actionId: 'app_increase_volume', options: { ...target, volume: value } },
				down: { actionId: 'app_decrease_volume', options: { ...target, volume: value } },
				set: { actionId: 'app_set_volume', options: { ...target, volume: value } },
			})[kind],
	}
}

// Icon inside a volume ring, with the level underneath. Red with a badge while muted,
// dimmed while the app has no audio session.
function tileElements(source) {
	const { icon, volume, muted, running } = source
	const level = expression(`${running} ? ${volume} : 0`)
	const ring = {
		type: 'gauge',
		...frame(7, 5, 86, 86),
		value: level,
		orientation: 'ring',
		startAngle: 225,
		endAngle: 135,
		ringWidth: 22,
		multiColour: false,
		trackStyle: 'dimmed',
		trackAmount: 40,
	}
	return [
		background(),
		{ type: 'image', id: 'halo', name: 'Halo', base64Image: icon.halo, fillMode: 'fill' },
		{
			...ring,
			id: 'ring',
			name: 'Volume ring',
			enabled: expression(`!${muted}`),
			stops: [{ value: 0, color: hex(icon.color), gradient: false }],
		},
		{
			...ring,
			id: 'ring_muted',
			name: 'Volume ring (muted)',
			enabled: expression(muted),
			stops: [{ value: 0, color: RED, gradient: false }],
		},
		{
			type: 'image',
			id: 'icon',
			name: 'Icon',
			...frame(34, 19, 32, 32),
			base64Image: icon.glyph,
			opacity: expression(`${running} ? (${muted} ? 35 : 100) : 22`),
		},
		{
			type: 'image',
			id: 'mute_badge',
			name: 'Mute badge',
			...frame(55, 38, 20, 20),
			base64Image: MUTE_BADGE,
			enabled: expression(muted),
		},
		label('level', 'Level', expression(`${running} ? (${muted} ? 'MUTE' : ${volume}) : 'OFF'`), {
			...frame(14, 56, 72, 27),
			fontsize: 84,
			color: expression(`${running} ? (${muted} ? ${RED} : ${WHITE}) : ${GREY}`),
		}),
	]
}

// Big rounded plus or minus in the colour of the source. The step size is in the preset name.
// Greyed out while the app has no audio session, like its tile.
function stepElements(source, kind) {
	const { running } = source
	const bar = (id, name, x, y, width, height) => ({
		type: 'box',
		id,
		name,
		...frame(x, y, width, height),
		color: expression(`${running} ? ${hex(source.icon.color)} : ${GREY}`),
		opacity: expression(`${running} ? 100 : 30`),
		cornerRadius: 100,
	})
	return [
		background(),
		{
			type: 'image',
			id: 'halo',
			name: 'Halo',
			base64Image: source.icon.halo,
			fillMode: 'fill',
			opacity: expression(`${running} ? 55 : 15`),
		},
		bar('sign_horizontal', 'Sign (horizontal bar)', 29, 43, 42, 13),
		...(kind === 'up' ? [bar('sign_vertical', 'Sign (vertical bar)', 43, 29, 13, 42)] : []),
	]
}

// Fixed level: a ring filled to that level.
function levelElements(source, level) {
	return [
		background(),
		{
			type: 'gauge',
			id: 'ring',
			name: 'Level ring',
			...frame(12, 12, 76, 76),
			value: level,
			orientation: 'ring',
			startAngle: 225,
			endAngle: 135,
			ringWidth: 22,
			multiColour: false,
			trackStyle: 'dimmed',
			trackAmount: 40,
			stops: [{ value: 0, color: hex(source.icon.color), gradient: false }],
		},
		label('text', 'Text', `${level}%`, { ...frame(27, 36, 46, 28), fontsize: 62 }),
	]
}

// The presets of one source. `essentials` keeps only the tile and one step size.
function sourcePresets(source, { essentials = false } = {}) {
	const { id, title, action } = source
	const presets = {}
	const groups = []
	const group = (key, name, ids) => groups.push({ id: `${id}_${key}`, type: 'simple', name, presets: ids })

	presets[`${id}_tile`] = layered(`${title}: mute`, tileElements(source), { down: [action('mute')] })

	const steps = essentials ? [CATALOGUE_STEP] : STEPS
	for (const step of steps) {
		presets[`${id}_up_${step}`] = layered(`${title} +${step}%`, stepElements(source, 'up'), {
			down: [action('up', step)],
		})
		presets[`${id}_down_${step}`] = layered(`${title} -${step}%`, stepElements(source, 'down'), {
			down: [action('down', step)],
		})
	}
	const stepIds = steps.flatMap((step) => [`${id}_up_${step}`, `${id}_down_${step}`])

	if (essentials) {
		group('strip', title, [`${id}_tile`, ...stepIds])
		return { presets, groups }
	}

	group('strip', 'Mute and volume steps', [`${id}_tile`, ...stepIds])

	for (const level of LEVELS) {
		presets[`${id}_set_${level}`] = layered(`${title} ${level}%`, levelElements(source, level), {
			down: [action('set', level)],
		})
	}
	group(
		'levels',
		'Set a level',
		LEVELS.map((level) => `${id}_set_${level}`)
	)

	// A Stream Deck + dial (or any rotary encoder): turn for ±step, press for mute.
	for (const step of DIAL_STEPS) {
		presets[`${id}_dial_${step}`] = layered(`${title}: dial ±${step}%`, tileElements(source), {
			down: [action('mute')],
			rotate_left: [action('down', step)],
			rotate_right: [action('up', step)],
		})
	}
	group(
		'dials',
		'Dials (turn for volume, press for mute)',
		DIAL_STEPS.map((step) => `${id}_dial_${step}`)
	)

	return { presets, groups }
}

function toolPresets(self) {
	const master = ICONS.master
	return {
		master_display: layered(
			'Output device',
			[
				background(),
				{ type: 'image', id: 'halo', name: 'Halo', base64Image: master.halo, fillMode: 'fill' },
				{ type: 'image', id: 'icon', name: 'Icon', ...frame(36, 8, 28, 28), base64Image: master.glyph },
				label('title', 'Title', 'OUTPUT', { ...frame(4, 40, 92, 14), fontsize: 70, color: GREY }),
				label('device', 'Device', `$(${self.label}:output_audio_device_name)`, {
					...frame(5, 55, 90, 40),
					fontsize: 34,
					weight: 'normal',
				}),
			],
			{ down: [{ actionId: 'getState', options: {} }] }
		),
		apps_refresh: layered(
			'Refresh the app list',
			[
				background(),
				{ type: 'image', id: 'icon', name: 'Icon', ...frame(34, 14, 32, 32), base64Image: ICONS.generic.glyph },
				label('text', 'Text', 'Refresh\\napps', { ...frame(5, 50, 90, 42), fontsize: 36 }),
			],
			{ down: [{ actionId: 'getApps', options: {} }] }
		),
	}
}

// Returns { structure, presets } for setPresetDefinitions: the master volume, one section per
// known app, then popular apps that were not seen yet, so that their keys can be placed before
// the app first plays audio.
export function getPresets(self) {
	const presets = {}
	const structure = []
	const addSection = (id, name, source, extra = {}) => {
		const built = sourcePresets(source)
		Object.assign(presets, built.presets)
		structure.push({ id, name, definitions: built.groups, ...extra })
	}

	addSection('master', 'Master volume', masterSource(self))

	const known = self.appRegistry.entries
	const knownIcons = new Set()
	for (const app of known) {
		const id = `app_${app.variableId}`
		const source = appSource(self, id, app)
		knownIcons.add(source.icon.key)
		addSection(id, app.title, source, { keywords: [app.name] })
	}

	const catalogue = []
	for (const [key, icon] of Object.entries(ICONS)) {
		if (!icon.app || knownIcons.has(key)) continue
		const app = { name: icon.app, title: icon.title, variableId: appVariableId(icon.app) }
		const built = sourcePresets(appSource(self, `catalogue_${key}`, app), { essentials: true })
		Object.assign(presets, built.presets)
		catalogue.push(...built.groups)
	}
	if (catalogue.length) {
		structure.push({
			id: 'catalogue',
			name: 'Popular apps',
			description: 'Apps that Remote Volume has not seen yet. Their keys start working once the app plays audio.',
			definitions: catalogue,
		})
	}

	const tools = toolPresets(self)
	Object.assign(presets, tools)
	structure.push({ id: 'tools', name: 'Tools', definitions: Object.keys(tools) })

	return { structure, presets }
}
