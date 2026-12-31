import { useEffect, useRef, useState, type PointerEvent } from "react";

type Drag = {
  pointer: number;
  from: number;
  to: number;
  grabOffset: number;
  distance: number;
  height: number;
};

/** Keep the hit targets still while previewing the order. The desktop shell
 * handles native file drags, so only the grip captures pointer input. */
export function usePackDrag(
  enabled: boolean,
  move: (from: number, to: number) => void,
) {
  const list = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<Drag | null>(null);
  const active = enabled && drag !== null;
  useEffect(() => {
    if (!active) {
      setDrag(null);
      return;
    }
    function cancel() {
      setDrag(null);
    }
    function key(event: KeyboardEvent) {
      if (event.key === "Escape") cancel();
    }
    window.addEventListener("keydown", key);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("blur", cancel);
    };
  }, [active]);

  function position(event: PointerEvent, current: Drag): Drag {
    const slots = list.current!;
    const bounds = slots.getBoundingClientRect();
    const { clientX: x, clientY: y } = event;
    if (
      x < bounds.left ||
      x > bounds.right ||
      y < bounds.top ||
      y > bounds.bottom
    )
      return { ...current, to: current.from, distance: 0 };
    const to = Array.from(slots.children).findIndex(
      (slot) => y < slot.getBoundingClientRect().bottom,
    );
    const origin = slots.children[current.from].getBoundingClientRect();
    return {
      ...current,
      to: to < 0 ? current.from : to,
      distance: y - origin.top - current.grabOffset,
    };
  }

  function grip(from: number) {
    function cancel(event: PointerEvent) {
      if (event.pointerId === drag?.pointer) setDrag(null);
    }
    return {
      onPointerDown(event: PointerEvent) {
        if (!enabled || drag || !event.isPrimary || event.button !== 0) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture(event.pointerId);
        const slot = list.current!.children[from].getBoundingClientRect();
        setDrag({
          pointer: event.pointerId,
          from,
          to: from,
          grabOffset: event.clientY - slot.top,
          distance: 0,
          height: slot.height,
        });
      },
      onPointerMove(event: PointerEvent) {
        if (active && event.pointerId === drag.pointer)
          setDrag(position(event, drag));
      },
      onPointerUp(event: PointerEvent) {
        if (!active || event.pointerId !== drag.pointer) return;
        const { to } = position(event, drag);
        setDrag(null);
        if (to !== from) move(from, to);
      },
      onPointerCancel: cancel,
      onLostPointerCapture: cancel,
    };
  }

  function offset(index: number) {
    if (!active) return 0;
    if (index === drag.from) return drag.distance;
    if (index > drag.from && index <= drag.to) return -drag.height;
    if (index < drag.from && index >= drag.to) return drag.height;
    return 0;
  }
  return { list, grip, offset, moving: active ? drag.from : null };
}
