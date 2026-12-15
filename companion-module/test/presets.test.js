import { test } from 'node:test'
import assert from 'node:assert/strict'
import { getPresets } from '../presets.js'
import { ICONS } from '../icons.generated.js'

const self = (entries = []) => ({ label: 'rv', appRegistry: { entries } })
const firefox = { name: 'firefox', title: 'Mozilla Firefox', variableId: 'firefox', running: true }

const referencedIds = (structure) =>
	structure.flatMap((section) =>
		section.definitions.flatMap((definition) => (typeof definition === 'string' ? [definition] : definition.presets))
	)
const elementsOf = (preset) => preset.elements.flatMap((element) => [element, ...(element.children ?? [])])
const actionsOf = (preset) => preset.steps.flatMap((step) => [...step.down, ...(step.rotate_left ?? []), ...(step.rotate_right ?? [])])

test('every preset listed in the structure is defined, and the other way round', () => {
	const { structure, presets } = getPresets(self([firefox]))
	const referenced = referencedIds(structure)
	assert.deepEqual([...referenced].sort(), Object.keys(presets).sort())
	assert.equal(new Set(referenced).size, referenced.length)
})

test('presets are layered buttons', () => {
	const { presets } = getPresets(self([firefox]))
	for (const [id, preset] of Object.entries(presets)) {
		assert.equal(preset.type, 'layered', id)
		assert.equal(preset.category, undefined, id)
	}
})

test('a known app gets its own section with its icon', () => {
	const { structure, presets } = getPresets(self([firefox]))
	const section = structure.find((entry) => entry.id === 'app_firefox')
	assert.ok(section)
	assert.equal(section.name, 'Mozilla Firefox')
	const tile = presets.app_firefox_tile
	assert.ok(elementsOf(tile).some((element) => element.type === 'image' && element.base64Image === ICONS.firefoxbrowser.glyph))
})

test('the app tile toggles mute and shows the volume of that app', () => {
	const { presets } = getPresets(self([firefox]))
	const tile = presets.app_firefox_tile
	assert.deepEqual(actionsOf(tile), [{ actionId: 'app_mute', options: { app: 'firefox', app_text: '', mute: 'toggle' } }])
	const ring = elementsOf(tile).find((element) => element.type === 'gauge')
	assert.equal(ring.orientation, 'ring')
	assert.ok(ring.value.isExpression)
	assert.ok(ring.value.value.includes('$(rv:app_firefox_volume)'))
})

test('step keys change the volume of the app by their step', () => {
	const { presets } = getPresets(self([firefox]))
	assert.deepEqual(actionsOf(presets.app_firefox_up_5), [
		{ actionId: 'app_increase_volume', options: { app: 'firefox', app_text: '', volume: 5 } },
	])
	assert.deepEqual(actionsOf(presets.app_firefox_down_1), [
		{ actionId: 'app_decrease_volume', options: { app: 'firefox', app_text: '', volume: 1 } },
	])
})

test('step keys are greyed out while the app has no audio session, like its tile', () => {
	const { presets } = getPresets(self([firefox]))
	for (const id of ['app_firefox_up_5', 'app_firefox_down_5']) {
		const elements = elementsOf(presets[id])
		const signs = elements.filter((element) => element.id.startsWith('sign_'))
		assert.ok(signs.length > 0, id)
		for (const sign of signs) {
			assert.ok(sign.color.isExpression, `${id} ${sign.id}`)
			assert.ok(sign.color.value.includes('$(rv:app_firefox_running)'), `${id} ${sign.id}`)
		}
		const halo = elements.find((element) => element.id === 'halo')
		assert.ok(halo.opacity.value.includes('$(rv:app_firefox_running)'), id)
	}
})

test('the dial preset turns for volume and presses for mute', () => {
	const { presets } = getPresets(self([firefox]))
	const [step] = presets.app_firefox_dial_2.steps
	assert.equal(step.rotate_left[0].actionId, 'app_decrease_volume')
	assert.equal(step.rotate_right[0].actionId, 'app_increase_volume')
	assert.equal(step.down[0].actionId, 'app_mute')
})

test('the master section uses the master actions and variables', () => {
	const { structure, presets } = getPresets(self())
	assert.equal(structure[0].id, 'master')
	assert.deepEqual(actionsOf(presets.master_tile), [{ actionId: 'mute', options: { mute: 'toggle' } }])
	assert.deepEqual(actionsOf(presets.master_up_10), [{ actionId: 'increaseVolume', options: { volume: 10 } }])
	const ring = elementsOf(presets.master_tile).find((element) => element.type === 'gauge')
	assert.ok(ring.value.value.includes('$(rv:volume)'))
})

test('popular apps that are not known yet are offered in one catalogue section', () => {
	const { structure, presets } = getPresets(self([firefox]))
	const catalogue = structure.find((entry) => entry.id === 'catalogue')
	assert.ok(catalogue)
	const ids = referencedIds([catalogue])
	assert.ok(ids.includes('catalogue_spotify_tile'))
	assert.ok(!ids.some((id) => id.includes('firefox')), 'a known app is not repeated in the catalogue')
	assert.deepEqual(actionsOf(presets.catalogue_spotify_tile), [
		{ actionId: 'app_mute', options: { app: 'Spotify', app_text: '', mute: 'toggle' } },
	])
})

test('an app unknown to the icon set still gets presets, with the generic icon', () => {
	const tool = { name: 'SomeUnknownTool', title: 'Some Tool', variableId: 'someunknowntool', running: true }
	const { presets } = getPresets(self([tool]))
	assert.ok(presets.app_someunknowntool_tile)
	assert.ok(elementsOf(presets.app_someunknowntool_tile).some((element) => element.base64Image === ICONS.generic.glyph))
})
