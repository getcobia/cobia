// SPDX-License-Identifier: AGPL-3.0-or-later
// Pages turned one view at a time, sliding the way the book reads. The view
// on screen has its neighbours beside it, so they're there when it's turned.

import { type PointerEvent as ReactPointerEvent, type ReactNode, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState } from 'react'
import { type ComicPage, tapZone } from '@cobia/shared/comics'
import { PageImage, useAspects } from './Page'
import type { Fit } from './prefs'

/** How far in, and where to; `smooth` eases there rather than following a finger. */
type Zoom = { z: number; x: number; y: number; smooth?: boolean }
const WHOLE: Zoom = { z: 1, x: 0, y: 0, smooth: true }
const MAX_ZOOM = 5

/** Views kept laid out on either side of the one on screen. */
const NEAR = 2

export type PagerHandle = {
  /** Scrolls on down a page taller than the screen; false once it's at the end that way. */
  scroll: (by: 1 | -1) => boolean
  zoom: (by: 1 | -1 | 0) => void
  zoomed: () => boolean
}

type Gesture = { x: number; y: number; t: number; zoom: Zoom; moved: boolean; mouse: boolean; pinch?: { d: number; z: number } }

export function Pager({
  ref,
  pages,
  views,
  at,
  url,
  rtl,
  fit,
  end,
  onGo,
  onTap,
  onTouchTurn,
}: {
  ref: React.Ref<PagerHandle>
  pages: ComicPage[]
  views: number[][]
  /** The view on screen, or `views.length` for what comes after the last page. */
  at: number
  url: (p: ComicPage) => string
  rtl: boolean
  fit: Fit
  end: ReactNode
  onGo: (at: number) => void
  onTap: () => void
  onTouchTurn: () => void
}) {
  const stage = useRef<HTMLDivElement>(null)
  const [size, setSize] = useState({ w: 0, h: 0 })
  const { aspect, learn } = useAspects(pages)
  const [zoom, setZoom] = useState<Zoom>(WHOLE)
  const [drag, setDrag] = useState<number | null>(null)
  const way = rtl ? -1 : 1

  useLayoutEffect(() => {
    const el = stage.current
    if (!el) return
    const measure = () => setSize({ w: el.clientWidth, h: el.clientHeight })
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [])

  // Turning one page slides to it; going further off goes straight there.
  const last = useRef(at)
  const slides = Math.abs(at - last.current) <= 1
  useEffect(() => {
    last.current = at
  }, [at])
  useLayoutEffect(() => setZoom(WHOLE), [at, views, fit])

  const boxOf = useCallback(
    (view: number[]) => {
      const total = view.reduce((sum, i) => sum + aspect(i), 0) || 0.7
      const height = Math.floor(fit === 'width' ? size.w / total : Math.min(size.h, size.w / total))
      const widths = view.map((i) => Math.round(aspect(i) * height))
      return { widths, height, width: widths.reduce((a, b) => a + b, 0) }
    },
    [aspect, fit, size],
  )

  const clamp = useCallback(
    (z: Zoom): Zoom => {
      if (z.z <= 1.02) return { ...WHOLE, smooth: z.smooth }
      const box = boxOf(views[at] ?? [])
      const mx = Math.max(0, (box.width * z.z - size.w) / 2)
      const my = Math.max(0, (box.height * z.z - size.h) / 2)
      return { ...z, x: Math.max(-mx, Math.min(mx, z.x)), y: Math.max(-my, Math.min(my, z.y)) }
    },
    [boxOf, views, at, size],
  )

  /** Zooms to `z`, keeping what's at `px`, `py` (from the middle of the stage) where it is. */
  const zoomTo = useCallback(
    (z: number, px: number, py: number, smooth: boolean, from: Zoom) => {
      const to = Math.max(1, Math.min(MAX_ZOOM, z))
      const k = to / from.z
      setZoom(clamp({ z: to, x: px - (px - from.x) * k, y: py - (py - from.y) * k, smooth }))
    },
    [clamp],
  )

  const panel = () => stage.current?.querySelector<HTMLElement>('[data-current]') ?? null
  useImperativeHandle(ref, () => ({
    scroll: (by) => {
      const el = panel()
      if (!el || zoom.z > 1) return false
      const room = by > 0 ? el.scrollHeight - el.clientHeight - el.scrollTop : el.scrollTop
      if (room < 4) return false
      el.scrollBy({ top: by * el.clientHeight * 0.85, behavior: 'smooth' })
      return true
    },
    zoom: (by) => {
      if (at >= views.length) return
      if (by === 0) setZoom(WHOLE)
      else zoomTo(zoom.z * (by > 0 ? 1.5 : 1 / 1.5), 0, 0, true, zoom)
    },
    zoomed: () => zoom.z > 1,
  }))

  const pointers = useRef(new Map<number, { x: number; y: number }>())
  const gesture = useRef<Gesture | null>(null)
  const tapped = useRef({ t: 0, x: 0, y: 0 })

  const middle = (x: number, y: number) => {
    const r = stage.current!.getBoundingClientRect()
    return { x: x - r.left - r.width / 2, y: y - r.top - r.height / 2 }
  }

  const onPointerDown = (e: ReactPointerEvent) => {
    if (e.button !== 0 || (e.target as Element).closest('button, a, input')) return
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
    const [a, b] = [...pointers.current.values()]
    gesture.current = b
      ? { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2, t: Date.now(), zoom, moved: true, mouse: false, pinch: { d: Math.hypot(a.x - b.x, a.y - b.y), z: zoom.z } }
      : { x: e.clientX, y: e.clientY, t: Date.now(), zoom, moved: false, mouse: e.pointerType === 'mouse' }
    if (b) setDrag(null)
  }

  const onPointerMove = (e: ReactPointerEvent) => {
    const g = gesture.current
    if (!g || !pointers.current.has(e.pointerId)) return
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY })
    if (g.pinch) {
      if (at >= views.length) return
      const [a, b] = [...pointers.current.values()]
      if (!b) return
      const p = middle(g.x, g.y)
      return zoomTo((g.pinch.z * Math.hypot(a.x - b.x, a.y - b.y)) / Math.max(1, g.pinch.d), p.x, p.y, false, g.zoom)
    }
    const dx = e.clientX - g.x
    const dy = e.clientY - g.y
    if (!g.moved) {
      if (Math.hypot(dx, dy) < 8) return
      g.moved = true
      e.currentTarget.setPointerCapture(e.pointerId)
    }
    if (g.zoom.z > 1) return setZoom(clamp({ ...g.zoom, x: g.zoom.x + dx, y: g.zoom.y + dy, smooth: false }))
    if (g.mouse) return
    // Past either end it only gives a little.
    const stuck = (at === 0 && dx * way > 0) || (at === views.length && dx * way < 0)
    setDrag(stuck ? dx * 0.2 : dx)
  }

  const onPointerUp = (e: ReactPointerEvent) => {
    if (!pointers.current.delete(e.pointerId)) return
    const g = gesture.current
    if (!g || pointers.current.size > 0) return
    gesture.current = null
    setDrag(null)
    if (g.pinch) return
    const dx = e.clientX - g.x
    if (g.moved) {
      if (g.mouse || g.zoom.z > 1) return
      const flung = Math.abs(dx) > 24 && Math.abs(dx) / Math.max(1, Date.now() - g.t) > 0.4
      if (!flung && Math.abs(dx) < size.w * 0.25) return
      const to = at - Math.sign(dx) * way
      if (to < 0 || to > views.length) return
      onTouchTurn()
      return onGo(to)
    }
    const r = stage.current!.getBoundingClientRect()
    const now = Date.now()
    const twice = now - tapped.current.t < 320 && Math.hypot(e.clientX - tapped.current.x, e.clientY - tapped.current.y) < 30
    tapped.current = { t: twice ? 0 : now, x: e.clientX, y: e.clientY }
    const zone = tapZone(e.clientX - r.left, r.width)
    if (zone === 'middle' || g.zoom.z > 1 || at === views.length) {
      if (twice && at < views.length) {
        const p = middle(e.clientX, e.clientY)
        if (g.zoom.z > 1) setZoom(WHOLE)
        else zoomTo(2.5, p.x, p.y, true, g.zoom)
        return
      }
      return onTap()
    }
    const to = at + (zone === 'right' ? 1 : -1) * way
    if (to < 0 || to > views.length) return
    if (!g.mouse) onTouchTurn()
    onGo(to)
  }

  // Ctrl and the wheel zoom the page rather than the browser. The wheel alone turns it, once a notch
  // or once for a whole swipe of a trackpad, or scrolls a page that's taller than the screen.
  const wheel = useRef({ sum: 0, then: 0, turned: 0 })
  const onWheel = useRef<(e: WheelEvent) => void>(() => {})
  onWheel.current = (e) => {
    if ((e.target as Element).closest('[data-scrolls]') && !e.ctrlKey) return
    if (e.ctrlKey) {
      e.preventDefault()
      if (at >= views.length) return
      const p = middle(e.clientX, e.clientY)
      return zoomTo(zoom.z * Math.exp(-e.deltaY / 250), p.x, p.y, false, zoom)
    }
    if (zoom.z > 1) {
      e.preventDefault()
      return setZoom(clamp({ ...zoom, x: zoom.x - e.deltaX, y: zoom.y - e.deltaY, smooth: false }))
    }
    const el = panel()
    if (el && el.scrollHeight > el.clientHeight + 4) return
    const now = Date.now()
    const w = wheel.current
    const quiet = now - w.then > 150
    const notch = e.deltaMode === 1 || Math.abs(e.deltaY) >= 100
    if (quiet) w.sum = 0
    w.then = now
    // A swipe coasts on after it's turned the page, until it's let up.
    if (now - w.turned < (notch ? 160 : 900) && !(quiet && !notch)) return
    w.sum += Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX * way : e.deltaY * (e.deltaMode === 1 ? 30 : 1)
    if (Math.abs(w.sum) < 50) return
    const to = at + Math.sign(w.sum)
    wheel.current = { sum: 0, then: now, turned: now }
    if (to >= 0 && to <= views.length) onGo(to)
  }
  useEffect(() => {
    const el = stage.current
    const listen = (e: WheelEvent) => onWheel.current(e)
    el?.addEventListener('wheel', listen, { passive: false })
    return () => el?.removeEventListener('wheel', listen)
  }, [])

  const near = []
  for (let v = Math.max(0, at - NEAR); v <= Math.min(views.length, at + NEAR); v++) near.push(v)

  return (
    <div
      ref={stage}
      className={`absolute inset-0 overflow-hidden outline-none select-none ${zoom.z > 1 ? 'cursor-grab active:cursor-grabbing' : ''}`}
      style={{ touchAction: fit === 'width' && zoom.z <= 1 ? 'pan-y' : 'none' }}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerUp}
      onPointerCancel={(e) => {
        pointers.current.delete(e.pointerId)
        gesture.current = null
        setDrag(null)
      }}
    >
      {size.w > 0 && (
        <div
          className={`absolute inset-0 will-change-transform ${drag === null && slides ? 'transition-transform duration-[260ms] ease-[cubic-bezier(.2,.8,.2,1)]' : ''}`}
          style={{ transform: `translate3d(${-way * at * size.w + (drag ?? 0)}px, 0, 0)` }}
        >
          {near.map((v) => {
            const here = v === at
            const view = views[v]
            const box = view && boxOf(view)
            return (
              <div
                key={v}
                data-current={here ? '' : undefined}
                aria-hidden={!here}
                inert={!here}
                className={`absolute inset-y-0 flex w-full ${fit === 'width' && !(here && zoom.z > 1) ? 'overflow-y-auto overscroll-contain' : 'overflow-hidden'}`}
                style={{ left: way * v * size.w }}
              >
                {!box ? (
                  <div className="m-auto p-6">{end}</div>
                ) : (
                  <div
                    className={`relative m-auto flex shrink-0 shadow-[0_0_0_1px_var(--color-line)] ${rtl ? 'flex-row-reverse' : ''} ${here && zoom.smooth ? 'transition-transform duration-200 ease-out' : ''}`}
                    style={{ width: box.width, height: box.height, transform: here && zoom.z > 1 ? `translate(${zoom.x}px, ${zoom.y}px) scale(${zoom.z})` : undefined }}
                  >
                    {view.map((i, n) => (
                      <PageImage key={i} src={url(pages[i])} number={i + 1} style={{ width: box.widths[n], height: box.height }} onAspect={(a) => learn(i, a)} />
                    ))}
                    {view.length > 1 && (
                      <div
                        aria-hidden
                        className="pointer-events-none absolute inset-y-0 w-[5%] -translate-x-1/2 bg-[linear-gradient(90deg,transparent,rgb(0_0_0/0.11)_50%,transparent)]"
                        style={{ left: rtl ? box.widths[1] : box.widths[0] }}
                      />
                    )}
                  </div>
                )}
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
