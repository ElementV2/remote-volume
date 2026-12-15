import { test } from 'node:test'
import assert from 'node:assert/strict'
import { APP_TEXT_CHOICE, appOptions, appVariableDefinitions, resolveAppOption } from '../apps.js'

test('the app of an action is the dropdown value', () => {
	assert.equal(resolveAppOption({ app: 'firefox', app_text: '' }), 'firefox')
})

test('with "Text or variable…" the app is the text field, already parsed by Companion', () => {
	assert.equal(resolveAppOption({ app: APP_TEXT_CHOICE, app_text: ' Spotify ' }), 'Spotify')
})

test('missing options give an empty app name', () => {
	assert.equal(resolveAppOption(undefined), '')
	assert.equal(resolveAppOption({}), '')
})

test('the text field is shown by an expression on a dropdown that cannot be an expression', () => {
	const [dropdown, text] = appOptions([])
	assert.equal(dropdown.disableAutoExpression, true)
	assert.equal(text.isVisible, undefined)
	assert.equal(text.isVisibleExpression, `$(options:app) == '${APP_TEXT_CHOICE}'`)
	assert.equal(text.useVariables, true)
})

test('variable definitions are keyed by variable id', () => {
	const definitions = appVariableDefinitions([{ title: 'Mozilla Firefox', variableId: 'firefox' }])
	assert.deepEqual(definitions, {
		app_names: { name: 'Names of the apps with an audio session (comma separated)' },
		app_firefox_volume: { name: 'Mozilla Firefox: volume' },
		app_firefox_muted: { name: 'Mozilla Firefox: mute state' },
		app_firefox_running: { name: 'Mozilla Firefox: has an audio session' },
	})
})
