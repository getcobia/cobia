// SPDX-License-Identifier: AGPL-3.0-or-later

const fs = require('node:fs')
const path = require('node:path')

/** Maps each exported Lucide icon name (including aliases) to its subpath in `lucide-react-native/icons/*`. */
function lucideIconMap() {
  const barrel = path.resolve(path.dirname(require.resolve('lucide-react-native')), '../esm/lucide-react-native.mjs')
  const map = new Map()
  for (const [, names, file] of fs.readFileSync(barrel, 'utf8').matchAll(/export\s*\{([^}]+)\}\s*from\s*'\.\/icons\/([^']+)\.mjs'/g)) {
    for (const [, alias] of names.matchAll(/default\s+as\s+(\w+)/g)) {
      map.set(alias, file)
    }
  }
  return map
}

/** Rewrites barrel imports from `lucide-react-native` to individual icon files so Metro doesn't bundle all ~1,900 icons. */
function lucideDirectImports({ types: t }) {
  const icons = lucideIconMap()
  return {
    visitor: {
      ImportDeclaration(nodePath) {
        const { node } = nodePath
        if (node.source.value !== 'lucide-react-native' || node.importKind === 'type') return
        const rewritten = []
        const remaining = []
        for (const spec of node.specifiers) {
          if (spec.type === 'ImportSpecifier' && spec.importKind !== 'type') {
            const imported = spec.imported.type === 'Identifier' ? spec.imported.name : spec.imported.value
            const file = icons.get(imported)
            if (file) {
              rewritten.push(t.importDeclaration([t.importDefaultSpecifier(spec.local)], t.stringLiteral(`lucide-react-native/icons/${file}`)))
              continue
            }
          }
          remaining.push(spec)
        }
        if (!rewritten.length) return
        if (remaining.length) {
          node.specifiers = remaining
          nodePath.insertBefore(rewritten)
        } else {
          nodePath.replaceWithMultiple(rewritten)
        }
      },
    },
  }
}

module.exports = (api) => {
  api.cache(true)
  return {
    presets: [['babel-preset-expo', { jsxImportSource: 'nativewind' }], 'nativewind/babel'],
    plugins: [lucideDirectImports],
  }
}
