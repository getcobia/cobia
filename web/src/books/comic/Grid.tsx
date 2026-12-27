// SPDX-License-Identifier: AGPL-3.0-or-later

import { X } from 'lucide-react'
import { useEffect, useLayoutEffect, useRef } from 'react'
import type { Chapter } from '@cobia/shared/books'
import { type ComicPage, isWide } from '@cobia/shared/comics'
import { Squircle } from '../../components/Squircle'
import { IconButton } from '../../components/ui'
import { thumb } from './Controls'

/** Every page small, a chapter at a time, to go straight to one. */
export function Grid({
  pages,
  chapters,
  url,
  current,
  rtl,
  onPick,
  onClose,
}: {
  pages: ComicPage[]
  chapters: Chapter[]
  url: (p: ComicPage) => string
  current: number[]
  rtl: boolean
  onPick: (page: number) => void
  onClose: () => void
}) {
  const list = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const here = list.current?.querySelector<HTMLElement>('[data-here]')
    here?.scrollIntoView({ block: 'center' })
    here?.focus({ preventScroll: true })
  }, [])
  const close = useRef(onClose)
  close.current = onClose
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' && e.key !== 'p') return
      e.preventDefault()
      close.current()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const starts = [...new Set([0, ...chapters.map((c) => c.block)])].filter((i) => i < pages.length).sort((a, b) => a - b)
  const parts = starts.map((from, n) => ({ from, to: starts[n + 1] ?? pages.length, title: chapters.find((c) => c.block === from)?.title }))
  return (
    <div role="dialog" aria-label="Pages" className="absolute inset-0 z-30 flex animate-[fade_150ms_ease-out] flex-col bg-canvas">
      <div className="flex h-12 shrink-0 items-center gap-2 border-b border-line px-3 sm:px-5">
        <p className="flex-1 text-[13px] font-medium">
          Pages <span className="ml-1 font-normal text-ink-3 tabular">{pages.length}</span>
        </p>
        <IconButton label="Close (Esc)" onClick={onClose}>
          <X className="size-4.5" />
        </IconButton>
      </div>
      <div ref={list} className="min-h-0 flex-1 overflow-y-auto px-3 pt-5 pb-12 sm:px-5">
        {parts.map((part) => (
          <section key={part.from} className="mx-auto mb-8 max-w-[90rem]">
            {part.title && <h2 className="mb-3 text-sm font-medium">{part.title}</h2>}
            <div dir={rtl ? 'rtl' : 'ltr'} className="grid grid-cols-[repeat(auto-fill,minmax(6rem,1fr))] gap-x-3 gap-y-4 sm:grid-cols-[repeat(auto-fill,minmax(8.5rem,1fr))] sm:gap-x-4">
              {pages.slice(part.from, part.to).map((p, n) => {
                const i = part.from + n
                const on = current.includes(i)
                return (
                  <button key={i} data-here={i === current[0] ? '' : undefined} aria-label={`Page ${i + 1}`} aria-current={on || undefined} onClick={() => onPick(i)} className={`group min-w-0 outline-none ${isWide(p) ? 'col-span-2' : ''}`}>
                    <div className={`rounded-xl p-1 transition-[background-color,box-shadow] ${on ? 'bg-press ring-2 ring-accent' : 'group-hover:bg-hover group-focus-visible:ring-2 group-focus-visible:ring-focus'}`}>
                      <Squircle radius={8} edge className="bg-raised" style={{ aspectRatio: isWide(p) ? 1.53 : 0.7 }}>
                        <img src={thumb(url(p), isWide(p) ? 320 : 160)} alt="" loading="lazy" decoding="async" className="size-full object-cover object-top" />
                      </Squircle>
                    </div>
                    <p className={`mt-1 text-center text-xs tabular ${on ? 'font-medium text-ink' : 'text-ink-3'}`}>{i + 1}</p>
                  </button>
                )
              })}
            </div>
          </section>
        ))}
      </div>
    </div>
  )
}
