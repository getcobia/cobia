// SPDX-License-Identifier: AGPL-3.0-or-later

import { type CSSProperties, useEffect, useState } from 'react'
import { type ComicPage, aspectOf } from '@cobia/shared/comics'
import { Button, Spinner } from '../../components/ui'

/** A page's picture, in a box its size from the start, with a way to try again when it doesn't come. */
export function PageImage({
  src,
  number,
  style,
  className = '',
  lazy = false,
  onAspect,
}: {
  src: string
  number: number
  style?: CSSProperties
  className?: string
  lazy?: boolean
  onAspect?: (aspect: number) => void
}) {
  const [state, setState] = useState<'loading' | 'shown' | 'failed'>('loading')
  const [attempt, setAttempt] = useState(0)
  useEffect(() => setState('loading'), [src])
  return (
    <div className={`relative shrink-0 overflow-hidden ${state === 'shown' ? '' : 'bg-raised'} ${className}`} style={style}>
      {state === 'loading' && (
        <div className="absolute inset-0 grid animate-[fade_300ms_ease-out_300ms_backwards] place-items-center text-ink-3">
          <Spinner />
        </div>
      )}
      {state === 'failed' && (
        <div className="absolute inset-0 grid place-content-center justify-items-center gap-3 p-4 text-center">
          <p className="text-sm text-ink-2">Page {number} didn't load</p>
          <Button
            onPointerUp={(e) => e.stopPropagation()}
            onClick={(e) => {
              e.stopPropagation()
              setState('loading')
              setAttempt((n) => n + 1)
            }}
          >
            Try again
          </Button>
        </div>
      )}
      {state !== 'failed' && (
        <img
          key={attempt}
          src={src}
          alt={`Page ${number}`}
          draggable={false}
          decoding="async"
          loading={lazy ? 'lazy' : undefined}
          onLoad={(e) => {
            setState('shown')
            const { naturalWidth: w, naturalHeight: h } = e.currentTarget
            if (w && h) onAspect?.(w / h)
          }}
          onError={() => setState('failed')}
          className={`block size-full transition-opacity duration-150 ${state === 'shown' ? 'opacity-100' : 'opacity-0'}`}
        />
      )}
    </div>
  )
}

/** The pages' shapes: as the server measured them, or as they turn out to be. */
export function useAspects(pages: ComicPage[]) {
  const [learned, setLearned] = useState<Record<number, number>>({})
  return {
    aspect: (i: number) => learned[i] ?? aspectOf(pages[i]),
    learn: (i: number, a: number) => {
      if (!pages[i].w) setLearned((was) => (Math.abs((was[i] ?? 0) - a) < 0.005 ? was : { ...was, [i]: a }))
    },
  }
}
