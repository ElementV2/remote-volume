import { appOptions, resolveAppOption } from './apps.js'

export function getFeedbackDefinitions(self) {
	return {
		muted: {
			type: 'boolean',
			name: 'Muted',
			description: 'Check if the audio is currently muted',
			options: [],
			callback: (feedback) => {
				return self.muted
			},
		},
		app_muted: {
			type: 'boolean',
			name: 'App muted',
			description: 'Check if an application is currently muted (false while the app has no audio session)',
			options: appOptions(self.appRegistry.entries),
			// Also called when the feedback is added or edited: the app is remembered here, so
			// that its variables exist before it first plays audio.
			callback: (feedback) => {
				const app = resolveAppOption(feedback.options)
				self.rememberApp(app)
				return self.appRegistry.findLive(app)?.muted === true
			},
		},
		app_running: {
			type: 'boolean',
			name: 'App has an audio session',
			description: 'Check if an application is running and has an audio session on the PC',
			options: appOptions(self.appRegistry.entries),
			callback: (feedback) => {
				const app = resolveAppOption(feedback.options)
				self.rememberApp(app)
				return Boolean(self.appRegistry.findLive(app))
			},
		},
	}
}
