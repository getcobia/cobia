// SPDX-License-Identifier: AGPL-3.0-or-later

import { List } from 'lucide-react'
import { type Chapter, chapterAt } from '@cobia/shared/books'
import { IconButton, Panel, Popover } from '../components/ui'

/** A book's chapters, to go to one; `note` is what's beside each: how far in it is, or its page. */
export function Contents({
  chapters,
  position,
  note,
  onJump,
  onOpenChange,
}: {
  chapters: Chapter[]
  position: number
  note: (chapter: Chapter) => string
  onJump: (block: number) => void
  onOpenChange?: (open: boolean) => void
}) {
  const here = chapterAt(chapters, position)
  return (
    <Popover
      align="end"
      portal
      onOpenChange={onOpenChange}
      trigger={({ toggle }) => (
        <IconButton label="Contents" onClick={toggle} disabled={chapters.length === 0}>
          <List className="size-4.5" />
        </IconButton>
      )}
    >
      {(close) => (
        <Panel className="over-pages max-h-[70vh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto p-1.5">
          {chapters.map((c, i) => (
            <button
              key={i}
              ref={(el) => {
                // Scrolls the list alone: scrollIntoView would scroll the book behind it too.
                const list = el?.parentElement
                if (!el || !list || c !== here) return
                list.scrollTop += el.getBoundingClientRect().top - list.getBoundingClientRect().top - (list.clientHeight - el.offsetHeight) / 2
              }}
              onClick={() => {
                close()
                onJump(c.block)
              }}
              className={`flex w-full items-baseline gap-3 rounded-lg px-2.5 py-1.5 text-left text-sm transition-colors hover:bg-hover ${c === here ? 'bg-press text-ink' : 'text-ink-2'}`}
              style={{ paddingLeft: `${0.625 + c.depth * 0.9}rem` }}
            >
              <span className="min-w-0 flex-1 truncate">{c.title}</span>
              <span className="shrink-0 text-2xs text-ink-3 tabular">{note(c)}</span>
            </button>
          ))}
        </Panel>
      )}
    </Popover>
  )
}
