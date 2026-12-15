import { test } from 'node:test'
import assert from 'node:assert/strict'
import { findIcon, ICON_ALIASES } from '../icons.js'
import { ICONS } from '../icons.generated.js'

const PNG = /^data:image\/png;base64,[A-Za-z0-9+/]+=*$/

test('finds an icon from a process name, ignoring case and .exe', () => {
	assert.equal(findIcon('Spotify.exe').key, 'spotify')
	assert.equal(findIcon('FIREFOX').key, 'firefoxbrowser')
	assert.equal(findIcon('AppleMusic').key, 'applemusic')
})

test('maps process names that differ from the product name', () => {
	assert.equal(findIcon('msedge').key, 'microsoftedge')
	assert.equal(findIcon('ms-teams').key, 'microsoftteams')
	assert.equal(findIcon('obs64').key, 'obsstudio')
	assert.equal(findIcon('vMix64').key, 'vmix')
	assert.equal(findIcon('POWERPNT').key, 'microsoftpowerpoint')
	assert.equal(findIcon('System Sounds').key, 'system')
})

test('matches a process name that carries a version or edition', () => {
	assert.equal(findIcon('Ableton Live 12 Suite').key, 'abletonlive')
})

test('falls back to the window title when the process name is unknown', () => {
	assert.equal(findIcon('ApplicationFrameHost', 'Netflix').key, 'netflix')
})

test('an unknown app gets the generic icon with a colour that stays the same', () => {
	const first = findIcon('SomeUnknownTool')
	assert.equal(first.key, 'generic')
	assert.deepEqual(findIcon('someunknowntool.exe'), first)
	assert.match(first.color, /^#[0-9A-F]{6}$/)
	assert.match(first.glyph, PNG)
	assert.match(first.halo, PNG)
})

test('unknown apps do not all share one colour', () => {
	const colors = new Set(['alpha', 'bravo', 'charlie', 'delta', 'echo', 'foxtrot'].map((name) => findIcon(name).color))
	assert.ok(colors.size > 1)
})

test('an empty name gets the generic icon', () => {
	assert.equal(findIcon('').key, 'generic')
	assert.equal(findIcon(undefined).key, 'generic')
})

test('every alias points to an icon that exists', () => {
	for (const [alias, key] of Object.entries(ICON_ALIASES)) {
		assert.ok(ICONS[key], `${alias} -> ${key}`)
	}
})

test('every icon has a colour, a glyph and a halo', () => {
	for (const [key, icon] of Object.entries(ICONS)) {
		assert.match(icon.color, /^#[0-9A-F]{6}$/, key)
		assert.match(icon.glyph, PNG, key)
		assert.match(icon.halo, PNG, key)
	}
})
