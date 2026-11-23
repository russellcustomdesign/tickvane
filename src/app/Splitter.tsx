// Draggable divider between panels. Mouse/touch drag, arrow keys (Shift = bigger steps), double-click = default size.
import { useRef, type CSSProperties, type KeyboardEvent, type PointerEvent } from "react";

interface Props {
  orientation: "vertical" | "horizontal";
  /** Current size (px) of the panel this divider controls. */
  value: number;
  min: number;
  max: number;
  /** +1: dragging right/down makes the panel bigger; -1: smaller (panel on the right / bottom). */
  direction: 1 | -1;
  label: string;
  className: string;
  style?: CSSProperties;
  onChange: (v: number) => void;
  onCommit: (v: number) => void;
  onReset: () => void;
}

export function Splitter({ orientation, value, min, max, direction, label, className, style, onChange, onCommit, onReset }: Props) {
  const start = useRef<{ at: number; value: number; last: number } | null>(null);
  const clamp = (v: number) => Math.round(Math.max(min, Math.min(max, v)));
  const coord = (e: PointerEvent) => (orientation === "vertical" ? e.clientX : e.clientY);

  const down = (e: PointerEvent<HTMLDivElement>) => {
    e.currentTarget.setPointerCapture(e.pointerId);
    start.current = { at: coord(e), value, last: value };
    e.preventDefault();
  };
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const s = start.current;
    if (!s) return;
    s.last = clamp(s.value + direction * (coord(e) - s.at));
    onChange(s.last);
  };
  const up = () => { const s = start.current; start.current = null; if (s) onCommit(s.last); };
  const key = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 64 : 16;
    const grow: Record<string, number> = orientation === "vertical" ? { ArrowLeft: -1, ArrowRight: 1 } : { ArrowUp: -1, ArrowDown: 1 };
    const d = grow[e.key];
    if (d) { const v = clamp(value + d * direction * step); onChange(v); onCommit(v); e.preventDefault(); }
    if (e.key === "Home") { onReset(); e.preventDefault(); }
  };

  return (
    <div role="separator" aria-orientation={orientation} aria-label={label} aria-valuenow={value} aria-valuemin={min} aria-valuemax={max}
      tabIndex={0} title={label} className={`splitter splitter-${orientation} ${className}`} style={style}
      onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} onDoubleClick={onReset} onKeyDown={key} />
  );
}
