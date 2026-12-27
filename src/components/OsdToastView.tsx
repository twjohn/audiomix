import React, { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowLeftRight,
  Layers,
  Mic,
  MicOff,
  Sliders,
  Sparkles,
  Volume2,
  VolumeX,
} from "lucide-react";

interface OsdToastPayload {
  title: string;
  subtitle: string;
  accent: string;
  icon: string;
  duration_ms: number;
  position?: string;
  seq: number;
}

const renderOsdIcon = (icon: string, accent: string) => {
  const props = { size: 13, color: accent };
  switch (icon) {
    case "mic_off":
      return <MicOff {...props} />;
    case "mic_on":
      return <Mic {...props} />;
    case "vol_off":
      return <VolumeX {...props} />;
    case "vol_on":
      return <Volume2 {...props} />;
    case "output":
      return <ArrowLeftRight {...props} />;
    case "chatmix":
      return <Sliders {...props} />;
    case "profile":
      return <Layers {...props} />;
    default:
      return <Sparkles {...props} />;
  }
};

export const OsdToastView: React.FC = () => {
  const [toast, setToast] = useState<OsdToastPayload | null>(null);
  const [visible, setVisible] = useState(false);
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listen<OsdToastPayload>("mixer://osd-toast", (ev) => {
      if (cancelled) return;
      const payload = ev.payload;
      setToast(payload);
      setVisible(true);
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
      timerRef.current = window.setTimeout(() => {
        setVisible(false);
      }, Math.max(600, payload.duration_ms));
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      cancelled = true;
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
      unlisten?.();
    };
  }, []);

  if (!toast) {
    return null;
  }

  const alignClass =
    toast.position === "top_left" || toast.position === "bottom_left"
      ? "align-left"
      : toast.position === "top_center"
        ? "align-center"
        : "align-right";

  return (
    <div className={`osd-stage ${alignClass}`}>
      <div
        key={toast.seq}
        className={`osd-pill ${visible ? "show" : "hide"}`}
        style={
          {
            "--osd-accent": toast.accent || "#38bdf8",
          } as React.CSSProperties
        }
      >
        <div className="osd-icon-badge">
          {renderOsdIcon(toast.icon, toast.accent || "#38bdf8")}
        </div>
        <div className="osd-text">
          <div className="osd-title">{toast.title}</div>
          <div className="osd-subtitle">{toast.subtitle}</div>
        </div>
        <div className="osd-brand-dot" />
      </div>
    </div>
  );
};
