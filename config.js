import { Regex } from '@companion-module/base'

export const ConfigFields = [
	{
		type: 'static-text',
		id: 'info',
		width: 12,
		label: 'Information',
		value:
			'Remote Volume must be running on the PC to control (icon in the Windows taskbar). Enter the IP address of that PC; its menu shows it as ws://IP:port.',
	},
	{
		type: 'textinput',
		id: 'targetIp',
		label: 'Target IP address',
		tooltip: 'For localhost use 127.0.0.1 (loopback IP)',
		default: '127.0.0.1',
		width: 12,
		regex: Regex.IP,
	},
	{
		type: 'number',
		id: 'targetPort',
		label: 'Port',
		default: 2501,
		min: 1,
		max: 65535,
		width: 6,
	},
	{
		type: 'checkbox',
		id: 'reconnect',
		label: 'Reconnect',
		tooltip: 'Reconnect automatically when the connection drops (after 0.5 s, then up to every 5 s)',
		width: 6,
		default: true,
	},
]
