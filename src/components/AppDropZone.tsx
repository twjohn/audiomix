import React from "react";
import { EyeOff, Headphones, Mic, X } from "lucide-react";
import { AppAudioSession, ChannelId } from "../types/mixer";

export type DropTargetId = ChannelId | "unassigned";

interface AppDropZoneProps {
  dropTarget: DropTargetId;
  title: string;
  accentColor: string;
  sessions: AppAudioSession[];
  isDraggingAny: boolean;
  isDropHover: boolean;
  draggingKey: string | null;
  acceptDrop: boolean;
  onStartDrag: (session: AppAudioSession, e: React.PointerEvent) => void;
  onUnassign?: (processName: string) => void;
  onHideApp?: (processName: string) => void;
}

export const AppDropZone: React.FC<AppDropZoneProps> = ({
  dropTarget,
  title,
  accentColor,
  sessions,
  isDraggingAny,
  isDropHover,
  draggingKey,
  acceptDrop,
  onStartDrag,
  onUnassign,
  onHideApp,
}) => {
  return (
    <div
      className={`apps-tray-wrap ${isDropHover && acceptDrop ? "drop-hover" : ""} ${
        isDraggingAny && acceptDrop ? "drop-ready" : ""
      }`}
      data-drop-target={acceptDrop ? dropTarget : undefined}
      style={{ "--tray-accent": accentColor } as React.CSSProperties}
      onClick={(e) => e.stopPropagation()}
    >
      <div className="apps-tray-header">
        <span>{title}</span>
        {sessions.length > 0 && (
          <span className="apps-tray-count">{sessions.length}</span>
        )}
      </div>

      <div className="apps-tray-box">
        {sessions.length === 0 ? (
          <div className="apps-tray-empty">
            {isDraggingAny && acceptDrop
              ? dropTarget === "unassigned"
                ? "Drop to unassign"
                : "Drop app here"
              : dropTarget === "mic"
                ? "Active mic apps"
                : ""}
          </div>
        ) : (
          sessions.map((s) => {
            const key = `${s.process_name.toLowerCase()}-${s.kind}`;
            const isCapture = s.kind === "capture";
            const isBeingDragged = draggingKey === key;
            const shortName = s.display_name.toUpperCase();
            const pillBg =
              dropTarget === "unassigned"
                ? "var(--unassigned-pill-bg)"
                : accentColor;
            const pillText =
              dropTarget === "unassigned" ? "var(--unassigned-pill-text)" : "#070b12";

            return (
              <div
                key={key}
                className={`app-pill ${!isCapture ? "draggable" : ""} ${
                  isBeingDragged ? "dragging-source" : ""
                }`}
                style={{
                  background: pillBg,
                  color: pillText,
                  borderColor:
                    dropTarget === "unassigned"
                      ? "rgba(148, 163, 184, 0.35)"
                      : accentColor,
                }}
                onPointerDown={(e) => {
                  if (e.button !== 0 || isCapture) return;
                  e.stopPropagation();
                  onStartDrag(s, e);
                }}
                title={
                  isCapture
                    ? `${s.display_name} (${s.process_name}) — Active Microphone App`
                    : `Drag ${s.display_name} (${s.process_name}) to any channel strip`
                }
              >
                {isCapture ? (
                  <Mic size={10} style={{ flexShrink: 0 }} />
                ) : (
                  <Headphones size={10} style={{ flexShrink: 0 }} />
                )}
                <span className="app-pill-label">{shortName}</span>
                {s.peak > 0.01 && <span className="app-pill-active-dot" />}
                {!isCapture && dropTarget !== "unassigned" && onUnassign && (
                  <button
                    className="app-pill-remove"
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      onUnassign(s.process_name);
                    }}
                    title="Move back to Apps to be routed"
                  >
                    <X size={9} />
                  </button>
                )}
                {!isCapture && dropTarget === "unassigned" && onHideApp && (
                  <button
                    className="app-pill-remove"
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      onHideApp(s.process_name);
                    }}
                    title={`Hide ${s.display_name} from Apps to be routed (restore in Apps & Devices)`}
                  >
                    <EyeOff size={9} />
                  </button>
                )}
              </div>
            );
          })
        )}
      </div>
    </div>
  );
};
