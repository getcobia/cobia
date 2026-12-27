// SPDX-License-Identifier: AGPL-3.0-or-later

import { BookOpen, RotateCcw } from 'lucide-react'
import { ButtonLink, Button, Panel } from '../../components/ui'
import type { BookCard, BookDetail } from '../api'
import { BookCover } from '../components'

/** What comes after the last page: the next in the series, when there's one. */
export function End({ book, next, onAgain }: { book: BookDetail; next: BookCard | null; onAgain: () => void }) {
  const id = String(book.id)
  return (
    <Panel radius={24} className="w-128 max-w-[calc(100vw-2rem)] p-5 text-ink sm:p-6">
      <div className="flex items-center gap-5 sm:gap-6">
        <BookCover book={next ?? book} size={336} className="w-28 shrink-0 sm:w-42" />
        <div className="min-w-0 flex-1">
          <p className="text-sm text-ink-3">{next ? 'Up next' : 'The end'}</p>
          <p className="mt-1.5 line-clamp-4 text-lg leading-snug font-semibold sm:text-xl">{(next ?? book).title}</p>
          {next && <p className="mt-1.5 text-sm text-ink-3 tabular">{next.length} pages</p>}
        </div>
      </div>
      <div className="mt-5 space-y-2.5 sm:mt-6">
        {next && (
          <ButtonLink to="/read/$id" params={{ id: String(next.id) }} replace variant="primary" size="lg" className="w-full">
            <BookOpen className="size-4.5" /> Read on
          </ButtonLink>
        )}
        <div className="flex gap-2">
          <Button size="lg" onClick={onAgain} className="flex-1">
            <RotateCcw className="size-4" /> Start over
          </Button>
          <ButtonLink to="/book/$id" params={{ id }} size="lg" className="flex-1">
            Book details
          </ButtonLink>
        </div>
      </div>
    </Panel>
  )
}
