import { useEffect, useRef, useState } from "react";
export function CardImageViewer({
  name,
  side,
  image,
  loading,
  onFlip,
  onClose,
  onImageError,
}: {
  name: string;
  side: "front" | "back";
  image?: string;
  loading: boolean;
  onFlip: () => void;
  onClose: () => void;
  onImageError: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [zoom, setZoom] = useState(1);
  useEffect(() => {
    const previous =
      document.activeElement instanceof HTMLElement
        ? document.activeElement
        : null;
    const element = dialog.current!;
    element.showModal();
    element.querySelector<HTMLButtonElement>("button")?.focus();
    return () => {
      element.close();
      if (previous?.isConnected) previous.focus();
    };
  }, []);
  useEffect(() => setZoom(1), [side]);
  return (
    <dialog
      ref={dialog}
      className="card-image-viewer"
      aria-label={`${name} image viewer`}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          onClose();
        }
      }}
    >
      <div className="card-image-viewer-panel">
        <div className="card-image-viewer-heading">
          <h2>
            {name} — {side}
          </h2>
          <button onClick={onClose}>Close image</button>
        </div>
        <div
          className="card-image-viewport"
          tabIndex={0}
          aria-label="Zoomed card image; scroll to inspect"
        >
          {image ? (
            <div
              className="card-image-scale"
              style={{ width: `${zoom * 100}%`, height: `${zoom * 100}%` }}
            >
              <img
                src={image}
                alt={`${name} — ${side} enlarged`}
                onError={onImageError}
              />
            </div>
          ) : (
            <p role="status">
              {loading
                ? "Loading image…"
                : `${side === "front" ? "Front" : "Back"} image unavailable`}
            </p>
          )}
        </div>
        <div className="actions">
          <button onClick={onFlip}>
            Show {side === "front" ? "back" : "front"}
          </button>
          <button
            disabled={!image || zoom <= 1}
            onClick={() => setZoom((v) => Math.max(1, v - 0.5))}
          >
            Zoom out
          </button>
          <output aria-label="Image zoom">{Math.round(zoom * 100)}%</output>
          <button
            disabled={!image || zoom >= 3}
            onClick={() => setZoom((v) => Math.min(3, v + 0.5))}
          >
            Zoom in
          </button>
          <button disabled={zoom === 1} onClick={() => setZoom(1)}>
            Fit image
          </button>
        </div>
      </div>
    </dialog>
  );
}
