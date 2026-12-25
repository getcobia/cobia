// SPDX-License-Identifier: AGPL-3.0-or-later
// Shrinks the release APK beyond what expo-build-properties exposes:
// - compresses classes*.dex (AGP leaves them uncompressed on API 28+);
// - keeps only English Android library resources;
// - turns off Fresco's GIF/WebP decoders (all images go through expo-image).

import { type ConfigPlugin, withAppBuildGradle, withGradleProperties } from 'expo/config-plugins'

const DEX = `        dex {
            useLegacyPackaging true
        }
`

const LOCALES = `        resourceConfigurations += ['en']
`

const plugin: ConfigPlugin = (config) => {
  config = withAppBuildGradle(config, (config) => {
    let gradle = config.modResults.contents
    const packaging = /packagingOptions \{\n/
    const defaultConfig = /defaultConfig \{\n/
    if (!packaging.test(gradle) || !defaultConfig.test(gradle)) {
      throw new Error('packaging: android/app/build.gradle has changed shape')
    }
    if (!gradle.includes('dex {\n')) {
      gradle = gradle.replace(packaging, (m) => m + DEX)
    }
    if (!gradle.includes('resourceConfigurations')) {
      gradle = gradle.replace(defaultConfig, (m) => m + LOCALES)
    }
    config.modResults.contents = gradle
    return config
  })

  return withGradleProperties(config, (config) => {
    for (const key of ['expo.gif.enabled', 'expo.webp.enabled']) {
      const entry = config.modResults.find((item) => item.type === 'property' && item.key === key)
      if (entry && entry.type === 'property') {
        entry.value = 'false'
      } else {
        config.modResults.push({ type: 'property', key, value: 'false' })
      }
    }
    return config
  })
}

export default plugin
