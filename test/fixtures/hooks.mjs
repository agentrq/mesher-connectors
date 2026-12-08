// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/** A hook.json the hooks tests share. */

const secret = { name: 'webhookSecret', label: 'Webhook secret', type: 'string', secret: true, required: true }

/** A valid hook.json, with `overrides`. */
export const hookDoc = (overrides = {}) => ({
  abiVersion: 1,
  name: 'demo',
  version: '1.0.0',
  description: 'Demo events.',
  group: 'software',
  category: 'developer-tools',
  icon: 'icon.svg',
  inputs: [secret],
  events: [{ name: 'demo.happened', description: 'Something happened.' }],
  ...overrides,
})

