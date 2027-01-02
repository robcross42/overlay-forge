import { useCallback, useEffect, useRef, useState } from "react";
import type { BrowserClient, BrowserSession } from "../browser/client";
import type { Command, Snapshot } from "./model";

const idleAfter = 15 * 60_000;

export function useBoard(client: BrowserClient, session: BrowserSession, visible: boolean) {
  const [data, setData] = useState<Snapshot>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [now, setNow] = useState(() => new Date());
  const [active, setActive] = useState(false);
  const sequence = useRef(0);
  const activity = useRef(0);
  const saving = useRef(false);
  const lastRead = useRef(0);
  const submit = useCallback(async (command: Command) => {
    if (saving.current) return false;
    const write = command.action !== "read" && command.action !== "pending";
    const request = ++sequence.current;
    if (write) {
      saving.current = true;
      setBusy(true);
    }
    lastRead.current = Date.now();
    try {
      const result = await client.endeavours(session.csrfToken, command);
      if (request !== sequence.current) return false;
      if (result.admin !== session.administrator) {
        setData(undefined);
        setError("Your view changed. Reload the page.");
        return false;
      }
      setData(result);
      setNow(new Date());
      setError("");
      return true;
    } catch (cause) {
      if (request === sequence.current) {
        if (!write) setData(undefined);
        setError(cause instanceof Error ? cause.message : "Unable to update the board.");
      }
      return false;
    } finally {
      if (write) {
        saving.current = false;
        setBusy(false);
      }
    }
  }, [client, session.csrfToken, session.administrator]);

  const refresh = useCallback(() => submit({ action: visible ? "read" : "pending" }), [submit, visible]);
  useEffect(() => {
    let lastTick = Date.now();
    const focused = () => document.visibilityState === "visible" && document.hasFocus();
    const check = () => {
      const time = Date.now();
      // Invalidate pre-sleep activity even if a suspended tab missed blur.
      if (time - lastTick > 60_000) activity.current = 0;
      lastTick = time;
      const present = focused() && time - activity.current < idleAfter;
      setActive(present);
      setNow(new Date(time));
      if (present && time - lastRead.current >= (visible ? 15_000 : 60_000)) void refresh();
    };
    const input = () => {
      if (!focused()) return;
      const returning = !activity.current || Date.now() - activity.current >= idleAfter || Date.now() - lastTick > 60_000;
      activity.current = Date.now();
      if (returning) {
        lastTick = activity.current;
        check();
      }
    };
    const pause = () => { activity.current = 0; setActive(false); };
    const focus = () => { pause(); if (focused()) void refresh(); };
    void refresh();
    setActive(focused() && Date.now() - activity.current < idleAfter);
    const timer = window.setInterval(check, 10_000);
    const events = ["pointerdown", "keydown", "wheel", "pointermove"];
    events.forEach(name => window.addEventListener(name, input, { passive: true }));
    window.addEventListener("focus", focus);
    window.addEventListener("blur", pause);
    document.addEventListener("visibilitychange", focus);
    return () => {
      window.clearInterval(timer);
      events.forEach(name => window.removeEventListener(name, input));
      window.removeEventListener("focus", focus);
      window.removeEventListener("blur", pause);
      document.removeEventListener("visibilitychange", focus);
    };
  }, [visible, refresh]);
  return { data, submit, busy, error, refresh, now, active };
}
