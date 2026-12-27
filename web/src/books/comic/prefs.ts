// SPDX-License-Identifier: AGPL-3.0-or-later
// How comics are read on this device: the layout and direction are kept for
// a series, how pages look for every comic.

import { useCallback, useEffect, useMemo, useState } from 'react'
import type { BookDocument } from '@cobia/shared/books'
import { type ComicPage, type ComicPrefs, defaultPrefs, prefsKey } from '@cobia/shared/comics'

export type Fit = 'screen' | 'width'
export type Backdrop = 'theme' | 'black' | 'white'
export type StripWidth = 'narrow' | 'normal' | 'wide' | 'full'
export type ComicLook = { fit: Fit; backdrop: Backdrop; width: StripWidth }

const LOOK: ComicLook = { fit: 'screen', backdrop: 'theme', width: 'normal' }
const LOOK_KEY = 'comic.look'

export const STRIP_WIDTHS: Record<StripWidth, string> = { narrow: '32rem', normal: '45rem', wide: '60rem', full: '100%' }

function load<T extends object>(key: string): Partial<T> {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(key) ?? '{}')
    return saved && typeof saved === 'object' ? (saved as Partial<T>) : {}
  } catch {
    return {}
  }
}

function save(key: string, value: object) {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  } catch {
    // Storage may be disabled.
  }
}

/** Room for two pages side by side. */
const roomy = () => innerWidth >= 700 && innerWidth > innerHeight * 1.15

export function useComicPrefs(book: { id: number; series?: string | null }, doc: BookDocument, pages: ComicPage[]) {
  const key = prefsKey(book)
  const [chosen, setChosen] = useState<Partial<ComicPrefs>>(() => load(key))
  const [look, setLook] = useState<ComicLook>(() => ({ ...LOOK, ...load<ComicLook>(LOOK_KEY) }))
  const [wide, setWide] = useState(roomy)
  useEffect(() => {
    const onResize = () => setWide(roomy())
    window.addEventListener('resize', onResize)
    return () => window.removeEventListener('resize', onResize)
  }, [])
  const prefs = useMemo<ComicPrefs>(() => ({ ...defaultPrefs(doc, pages, wide), ...chosen }), [doc, pages, wide, chosen])
  const change = useCallback(
    (by: Partial<ComicPrefs>) => {
      const next = { ...chosen, ...by }
      setChosen(next)
      save(key, next)
    },
    [chosen, key],
  )
  const restyle = useCallback(
    (by: Partial<ComicLook>) => {
      const next = { ...look, ...by }
      setLook(next)
      save(LOOK_KEY, next)
    },
    [look],
  )
  return { prefs, look, change, restyle }
}
