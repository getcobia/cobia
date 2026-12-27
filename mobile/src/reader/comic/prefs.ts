// SPDX-License-Identifier: AGPL-3.0-or-later
// How comics are read on this device (web/src/books/comic/prefs.ts): the
// layout and direction are kept for a series, how pages look for every comic.

import type { BookDocument } from '@cobia/shared/books'
import { type ComicPage, type ComicPrefs, defaultPrefs, prefsKey } from '@cobia/shared/comics'
import { useMemo, useState } from 'react'
import { read, stored, write } from '../../storage'

export type ComicLook = { fit: 'screen' | 'width'; backdrop: 'theme' | 'black' | 'white' }

const look = stored<ComicLook>('comic.look', { fit: 'screen', backdrop: 'theme' })

export function useComicPrefs(book: { id: number; series?: string | null }, doc: BookDocument, pages: ComicPage[], wide: boolean) {
  const key = prefsKey(book)
  const [chosen, setChosen] = useState<Partial<ComicPrefs>>(() => read(key) ?? {})
  const prefs = useMemo<ComicPrefs>(() => ({ ...defaultPrefs(doc, pages, wide), ...chosen }), [doc, pages, wide, chosen])
  const shown = look.use()
  return {
    prefs,
    look: shown,
    change: (by: Partial<ComicPrefs>) => {
      const next = { ...chosen, ...by }
      setChosen(next)
      write(key, next)
    },
    restyle: (by: Partial<ComicLook>) => look.set({ ...shown, ...by }),
  }
}
