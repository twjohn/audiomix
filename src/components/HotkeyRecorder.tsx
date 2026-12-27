import React, { useEffect, useRef, useState } from "react";
import { Keyboard, X } from "lucide-react";
import { mixerApi } from "../utils/tauriBridge";

interface HotkeyRecorderProps {
  value: string;
  onChange: (spec: string) => void;
  placeholder?: string;
  /** Allow single non-modifier keys (CapsLock, V, etc.) and mouse buttons (Mouse3/4/5) for Push-to-Mute/Talk. */
  allowSingleKeyAndMouse?: boolean;
}

const STANDALONE_KEYS = new Set([
  "Pause",
  "ScrollLock",
  "Insert",
  "Home",
  "End",
  "PageUp",
  "PageDown",
  "Num0",
  "Num1",
  "Num2",
  "Num3",
  "Num4",
  "Num5",
  "Num6",
  "Num7",
  "Num8",
  "Num9",
  "Num*",
  "NumpadAdd",
  "Num-",
  "Num.",
  "Num/",
]);

function isStandaloneAllowed(keyToken: string): boolean {
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(keyToken)) return true;
  return STANDALONE_KEYS.has(keyToken);
}

function eventToKeyToken(e: KeyboardEvent): string | null {
  const code = e.code;
  if (
    code === "ControlLeft" ||
    code === "ControlRight" ||
    code === "AltLeft" ||
    code === "AltRight" ||
    code === "ShiftLeft" ||
    code === "ShiftRight" ||
    code === "MetaLeft" ||
    code === "MetaRight"
  ) {
    return null;
  }

  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) return code;
  if (/^Numpad[0-9]$/.test(code)) return `Num${code.slice(6)}`;

  const codeMap: Record<string, string> = {
    NumpadMultiply: "Num*",
    NumpadAdd: "NumpadAdd",
    NumpadSubtract: "Num-",
    NumpadDecimal: "Num.",
    NumpadDivide: "Num/",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    ArrowUp: "Up",
    ArrowDown: "Down",
    Space: "Space",
    Tab: "Tab",
    Backspace: "Backspace",
    CapsLock: "CapsLock",
    Pause: "Pause",
    ScrollLock: "ScrollLock",
    Insert: "Insert",
    Delete: "Delete",
    Home: "Home",
    End: "End",
    PageUp: "PageUp",
    PageDown: "PageDown",
    Backquote: "`",
    Minus: "-",
    Equal: "=",
    BracketLeft: "[",
    BracketRight: "]",
    Backslash: "\\",
    Semicolon: ";",
    Quote: "'",
    Comma: ",",
    Period: ".",
    Slash: "/",
  };
  return codeMap[code] ?? null;
}

function isUnset(val: string): boolean {
  const t = val.trim().toLowerCase();
  return t === "" || t === "none" || t === "off" || t === "disabled";
}

export const HotkeyRecorder: React.FC<HotkeyRecorderProps> = ({
  value,
  onChange,
  placeholder = "Click to record",
  allowSingleKeyAndMouse = false,
}) => {
  const [recording, setRecording] = useState(false);
  const [heldMods, setHeldMods] = useState<string[]>([]);
  const [hint, setHint] = useState<string | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const btnRef = useRef<HTMLButtonElement | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;

  useEffect(() => {
    if (!recording) return;

    let finished = false;
    let pollTimer: number | null = null;
    let pollInFlight = false;

    void mixerApi.setHotkeyRecording(true);

    const finishRecording = (nextSpec?: string) => {
      if (finished) return;
      finished = true;
      if (pollTimer !== null) {
        window.clearInterval(pollTimer);
        pollTimer = null;
      }
      void mixerApi.setHotkeyRecording(false);
      setRecording(false);
      setHeldMods([]);
      setHint(null);
      btnRef.current?.blur();
      if (nextSpec !== undefined) {
        onChangeRef.current(nextSpec);
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();

      if (e.code === "Escape") {
        finishRecording();
        return;
      }

      if (allowSingleKeyAndMouse) {
        const singleModMap: Record<string, string> = {
          ControlRight: "RightCtrl",
          AltRight: "RightAlt",
          ShiftRight: "RightShift",
        };
        if (singleModMap[e.code] && !e.metaKey) {
          finishRecording(singleModMap[e.code]);
          return;
        }
      }

      const mods: string[] = [];
      if (e.ctrlKey) mods.push("Ctrl");
      if (e.altKey) mods.push("Alt");
      if (e.shiftKey) mods.push("Shift");
      if (e.metaKey) mods.push("Win");
      setHeldMods(mods);

      const token = eventToKeyToken(e);
      if (!token) {
        setHint(null);
        return;
      }

      if (!allowSingleKeyAndMouse && mods.length === 0 && !isStandaloneAllowed(token)) {
        setHint("Add Ctrl, Alt, or Shift");
        return;
      }

      finishRecording([...mods, token].join("+"));
    };

    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code === "Space" || e.code === "Enter") {
        e.preventDefault();
        e.stopPropagation();
      }
      const mods: string[] = [];
      if (e.ctrlKey) mods.push("Ctrl");
      if (e.altKey) mods.push("Alt");
      if (e.shiftKey) mods.push("Shift");
      if (e.metaKey) mods.push("Win");
      setHeldMods(mods);
    };

    const onMouseDown = (e: MouseEvent) => {
      if (allowSingleKeyAndMouse) {
        const mouseBtnMap: Record<number, string> = {
          1: "Mouse3",
          3: "Mouse4",
          4: "Mouse5",
        };
        const mapped = mouseBtnMap[e.button];
        if (mapped) {
          e.preventDefault();
          e.stopPropagation();
          finishRecording(mapped);
          return;
        }
      }
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) {
        finishRecording();
      }
    };

    const onAuxClick = (e: MouseEvent) => {
      if (allowSingleKeyAndMouse && (e.button === 1 || e.button === 3 || e.button === 4)) {
        e.preventDefault();
        e.stopPropagation();
      }
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("auxclick", onAuxClick, true);

    // Poll Win32 raw key state (`GetAsyncKeyState`) while recording so shortcuts swallowed
    // at the OS level by another app's `RegisterHotKey` (or AudioMix's own hotkeys) are still
    // captured and cleanly reported as "already reserved / already assigned".
    const startPollTimeout = window.setTimeout(() => {
      if (finished) return;
      pollTimer = window.setInterval(() => {
        if (finished || pollInFlight) return;
        pollInFlight = true;
        void mixerApi
          .pollHotkeyCapture(allowSingleKeyAndMouse)
          .then((captured) => {
            if (captured && !finished) {
              finishRecording(captured);
            }
          })
          .catch(() => {})
          .finally(() => {
            pollInFlight = false;
          });
      }, 40);
    }, 120);

    return () => {
      finished = true;
      window.clearTimeout(startPollTimeout);
      if (pollTimer !== null) {
        window.clearInterval(pollTimer);
      }
      void mixerApi.setHotkeyRecording(false);
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("auxclick", onAuxClick, true);
    };
  }, [allowSingleKeyAndMouse, recording]);

  const unset = isUnset(value);
  const parts = unset
    ? []
    : value
        .split("+")
        .map((p) => p.trim())
        .filter(Boolean);

  return (
    <div className="hotkey-recorder-wrap" ref={wrapRef}>
      <button
        ref={btnRef}
        type="button"
        className={`hotkey-recorder-btn ${recording ? "recording" : ""} ${
          unset ? "unset" : ""
        }`}
        onClick={() => {
          setRecording((r) => !r);
          setHeldMods([]);
          setHint(null);
        }}
        title={
          recording
            ? allowSingleKeyAndMouse
              ? "Press any key or Mouse4/Mouse5 (Esc to cancel)"
              : "Press any key combo (or Esc to cancel)"
            : allowSingleKeyAndMouse
              ? "Click, then press any key (CapsLock, V, Pause, RightCtrl) or Mouse4 / Mouse5"
              : "Click, then press any key combination (e.g. Ctrl+Alt+X, F10, Num5, Pause)"
        }
      >
        {recording ? (
          <span className="hotkey-recording-prompt">
            <Keyboard size={11} />
            {hint
              ? hint
              : heldMods.length > 0
                ? `${heldMods.join(" + ")} + …`
                : allowSingleKeyAndMouse
                  ? "Press key / Mouse4-5…"
                  : "Press keys…"}
          </span>
        ) : parts.length > 0 ? (
          <span className="hotkey-keycaps">
            {parts.map((part, idx) => (
              <React.Fragment key={`${part}-${idx}`}>
                {idx > 0 && <span className="hotkey-plus">+</span>}
                <kbd className="hotkey-cap-pill">
                  {part.toLowerCase() === "numpadadd" ? "Num+" : part}
                </kbd>
              </React.Fragment>
            ))}
          </span>
        ) : (
          <span className="hotkey-placeholder">{placeholder}</span>
        )}
      </button>

      {!unset && !recording && (
        <button
          type="button"
          className="hotkey-clear-btn"
          onClick={() => onChange("None")}
          title="Clear / disable this hotkey"
        >
          <X size={11} />
        </button>
      )}
    </div>
  );
};
