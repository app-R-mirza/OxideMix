import { useState } from 'react';
import { X } from 'lucide-react';
import { InputKind } from '../contracts/schema';

interface AddInputModalProps {
  onClose: () => void;
  onAdd: (payload: {
    name: string;
    kind: InputKind;
    resolution: string;
    fps: number;
    chromaKey?: boolean;
    titleText?: string;
    subtitleText?: string;
  }) => void;
}

const INPUT_KINDS: { kind: InputKind; label: string; desc: string }[] = [
  { kind: 'camera', label: 'Camera / Capture', desc: 'Webcam, HDMI/SDI capture card (simulasi).' },
  { kind: 'ndi_srt', label: 'NDI / SRT Stream', desc: 'Remote guest atau network feed.' },
  { kind: 'video_list', label: 'Video / List', desc: 'Clip VT, bumper, atau playlist.' },
  { kind: 'image', label: 'Image / Graphic', desc: 'Backdrop statis atau slide acara.' },
  { kind: 'title', label: 'Title / Lower Third', desc: 'Grafis overlay teks dengan alpha channel.' },
  { kind: 'multiview', label: 'MultiView Scene', desc: 'Komposisi split-screen & PIP multi-layer.' },
  { kind: 'color_blank', label: 'Color / Test Bars', desc: 'SMPTE color bars atau blank source.' },
];

export function AddInputModal({ onClose, onAdd }: AddInputModalProps) {
  const [kind, setKind] = useState<InputKind>('camera');
  const [name, setName] = useState('CAM 4 Angle B');
  const [resolution, setResolution] = useState('1920x1080');
  const [fps, setFps] = useState(60);
  const [chromaKey, setChromaKey] = useState(false);
  const [titleText, setTitleText] = useState('Breaking Update');
  const [subtitleText, setSubtitleText] = useState('OxideMix Studio Broadcast');

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    onAdd({
      name: name.trim(),
      kind,
      resolution,
      fps,
      chromaKey,
      titleText: kind === 'title' ? titleText : undefined,
      subtitleText: kind === 'title' ? subtitleText : undefined,
    });
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="add-input-title"
    >
      <form
        onSubmit={handleSubmit}
        className="w-full max-w-xl bg-[#111720] border border-[#263242] rounded-md overflow-hidden"
      >
        <header className="flex items-center justify-between px-5 py-3.5 border-b border-[#263242]">
          <div>
            <h2 id="add-input-title" className="text-base font-semibold text-[#E8EEF5]">
              Add Input (Simulasi)
            </h2>
            <p className="text-xs text-[#94A3B8] mt-0.5">
              Input baru divalidasi kontrak JSON Schema v1.0.0 sebelum masuk ke Input Bar
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-2 text-[#94A3B8] hover:text-[#E8EEF5] hover:bg-[#18212C] rounded"
            aria-label="Tutup"
          >
            <X className="w-4 h-4" />
          </button>
        </header>

        <div className="p-5 space-y-4">
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
            {INPUT_KINDS.map((item) => (
              <button
                key={item.kind}
                type="button"
                onClick={() => {
                  setKind(item.kind);
                  setName(
                    item.kind === 'title'
                      ? 'Lower Third Guest'
                      : item.kind === 'multiview'
                        ? 'MultiView PIP'
                        : item.kind === 'ndi_srt'
                          ? 'SRT Remote Feed'
                          : item.kind === 'video_list'
                            ? 'VT Highlight Clip'
                            : item.kind === 'image'
                              ? 'Graphic Slide'
                              : item.kind === 'color_blank'
                                ? 'Test Color Bars'
                                : 'CAM 4 Angle B'
                  );
                }}
                className={`p-2.5 text-left rounded border transition-colors ${
                  kind === item.kind
                    ? 'bg-[#18212C] border-[#2563EB] text-[#E8EEF5]'
                    : 'bg-[#0B0F14] border-[#263242] text-[#94A3B8] hover:border-[#334357]'
                }`}
              >
                <div className="text-xs font-semibold text-[#E8EEF5]">{item.label}</div>
                <div className="text-[11px] text-[#64748B] mt-0.5">{item.desc}</div>
              </button>
            ))}
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <label className="sm:col-span-2 space-y-1">
              <span className="text-xs text-[#94A3B8]">Nama Input</span>
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                required
                className="w-full px-3 py-2 text-sm bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5] focus:outline-none focus:border-[#2563EB]"
              />
            </label>
            <label className="space-y-1">
              <span className="text-xs text-[#94A3B8]">Format</span>
              <select
                value={`${resolution}@${fps}`}
                onChange={(e) => {
                  const [r, f] = e.target.value.split('@');
                  setResolution(r);
                  setFps(Number(f));
                }}
                className="w-full px-2.5 py-2 text-xs font-mono bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
              >
                <option value="1920x1080@60">1080p60</option>
                <option value="1920x1080@30">1080p30</option>
                <option value="1280x720@60">720p60</option>
                <option value="1280x720@30">720p30</option>
              </select>
            </label>
          </div>

          {kind === 'camera' && (
            <label className="flex items-center gap-2 text-xs text-[#CBD5E1] cursor-pointer">
              <input
                type="checkbox"
                checked={chromaKey}
                onChange={(e) => setChromaKey(e.target.checked)}
                className="accent-[#16A34A]"
              />
              Aktifkan Colour / Chroma Key awal
            </label>
          )}

          {kind === 'title' && (
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="space-y-1">
                <span className="text-xs text-[#94A3B8]">Headline</span>
                <input
                  value={titleText}
                  onChange={(e) => setTitleText(e.target.value)}
                  className="w-full px-3 py-1.5 text-sm bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
                />
              </label>
              <label className="space-y-1">
                <span className="text-xs text-[#94A3B8]">Subtitle</span>
                <input
                  value={subtitleText}
                  onChange={(e) => setSubtitleText(e.target.value)}
                  className="w-full px-3 py-1.5 text-sm bg-[#0B0F14] border border-[#263242] rounded text-[#E8EEF5]"
                />
              </label>
            </div>
          )}
        </div>

        <footer className="flex items-center justify-end gap-2 px-5 py-3 border-t border-[#263242] bg-[#0B0F14]/50">
          <button
            type="button"
            onClick={onClose}
            className="px-3.5 py-1.5 text-xs font-medium text-[#94A3B8] hover:text-[#E8EEF5]"
          >
            Batal
          </button>
          <button
            type="submit"
            className="px-4 py-1.5 text-xs font-medium bg-[#2563EB] hover:bg-[#1D4ED8] rounded text-white"
          >
            Tambahkan Input
          </button>
        </footer>
      </form>
    </div>
  );
}
