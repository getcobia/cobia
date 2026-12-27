// SPDX-License-Identifier: AGPL-3.0-or-later
// Stands in for packages the app bundles nothing of (metro.config.js). What
// imports them still calls some of their functions as it loads.

const nothing = () => undefined

module.exports = new Proxy(
  {},
  {
    get: (_, name) => {
      if (name === '__esModule') return true
      if (name === 'then' || typeof name === 'symbol') return undefined
      return nothing
    },
  },
)
