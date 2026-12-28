import { useEffect, useRef } from 'react';
import {
  ActiveTransition,
  InputItem,
  OverlayChannel,
} from '../contracts/schema';

interface FeedCanvasProps {
  input: InputItem;
  allInputs: InputItem[];
  overlays?: OverlayChannel[];
  transition?: ActiveTransition | null;
  secondaryInput?: InputItem | null;
  animate?: boolean;
  className?: string;
  compact?: boolean;
}

function drawRoundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
) {
  const rad = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + rad, y);
  ctx.arcTo(x + w, y, x + w, y + h, rad);
  ctx.arcTo(x + w, y + h, x, y + h, rad);
  ctx.arcTo(x, y + h, x, y, rad);
  ctx.arcTo(x, y, x + w, y, rad);
  ctx.closePath();
}

function drawSingleInput(
  ctx: CanvasRenderingContext2D,
  input: InputItem,
  allInputs: InputItem[],
  x: number,
  y: number,
  w: number,
  h: number,
  t: number,
  isOverlayPass: boolean,
  compact: boolean,
  depth = 0
) {
  ctx.save();

  // Clip rounded border if configured
  const rad = input.border.radius > 0 ? (input.border.radius / 32) * Math.min(w, h) * 0.16 : 0;
  drawRoundedRectPath(ctx, x, y, w, h, rad);
  ctx.clip();

  // Transparent background for title overlays
  if (input.kind === 'title') {
    if (!isOverlayPass) {
      // Checkerboard alpha backdrop when viewed alone on monitor/card
      const cell = Math.max(6, Math.round(w / 24));
      for (let cy = y; cy < y + h; cy += cell) {
        for (let cx = x; cx < x + w; cx += cell) {
          const even = ((Math.floor((cx - x) / cell) + Math.floor((cy - y) / cell)) % 2) === 0;
          ctx.fillStyle = even ? '#131A24' : '#0E141C';
          ctx.fillRect(cx, cy, cell, cell);
        }
      }
    }
    const barH = h * 0.2;
    const barW = w * 0.72;
    const bx = x + w * 0.05;
    const by = y + h * 0.72;

    ctx.fillStyle = 'rgba(11, 15, 20, 0.88)';
    ctx.fillRect(bx, by, barW, barH);
    ctx.fillStyle = '#2563EB';
    ctx.fillRect(bx, by, Math.max(4, w * 0.012), barH);
    ctx.fillStyle = 'rgba(37, 99, 235, 0.25)';
    ctx.fillRect(bx + w * 0.012, by + barH - 2, barW - w * 0.012, 2);

    ctx.fillStyle = '#E8EEF5';
    ctx.font = `600 ${Math.max(9, Math.round(h * 0.075))}px "Plus Jakarta Sans", sans-serif`;
    ctx.textBaseline = 'middle';
    ctx.fillText(input.titleText || input.name, bx + w * 0.032, by + barH * 0.38);

    ctx.fillStyle = '#94A3B8';
    ctx.font = `400 ${Math.max(7, Math.round(h * 0.045))}px "Plus Jakarta Sans", sans-serif`;
    ctx.fillText(
      input.subtitleText || 'Lower Third Graphic · Alpha Channel',
      bx + w * 0.032,
      by + barH * 0.73
    );

    ctx.restore();
    return;
  }

  if (input.kind === 'multiview' && depth < 2) {
    ctx.fillStyle = '#0D131A';
    ctx.fillRect(x, y, w, h);
    const sorted = [...input.layers].sort((a, b) => a.zIndex - b.zIndex);
    for (const layer of sorted) {
      const child = allInputs.find((i) => i.id === layer.inputId);
      if (!child) continue;
      const lw = (layer.scale / 100) * w;
      const lh = (layer.scale / 100) * h;
      const lx = x + (layer.x / 100) * w;
      const ly = y + (layer.y / 100) * h;
      drawSingleInput(
        ctx,
        child,
        allInputs,
        lx,
        ly,
        lw,
        lh,
        t,
        child.kind === 'title',
        compact,
        depth + 1
      );
      if (layer.zIndex > 0) {
        ctx.strokeStyle = 'rgba(232,238,245,0.45)';
        ctx.lineWidth = Math.max(1, w * 0.004);
        ctx.strokeRect(lx, ly, lw, lh);
      }
    }
    ctx.restore();
    return;
  }

  if (input.kind === 'color_blank') {
    const bars = [
      '#C0C0C0',
      '#C0C000',
      '#00C0C0',
      '#00C000',
      '#C000C0',
      '#C00000',
      '#0000C0',
    ];
    const bw = w / bars.length;
    bars.forEach((col, i) => {
      ctx.fillStyle = col;
      ctx.fillRect(x + i * bw, y, bw + 1, h * 0.68);
    });
    const mid = ['#0000C0', '#111111', '#C000C0', '#111111', '#00C0C0', '#111111', '#C0C0C0'];
    mid.forEach((col, i) => {
      ctx.fillStyle = col;
      ctx.fillRect(x + i * bw, y + h * 0.68, bw + 1, h * 0.09);
    });
    ctx.fillStyle = '#0F1115';
    ctx.fillRect(x, y + h * 0.77, w, h * 0.23);
    ctx.fillStyle = '#FFFFFF';
    ctx.fillRect(x + w * 0.14, y + h * 0.77, w * 0.16, h * 0.23);
    ctx.fillStyle = '#334155';
    ctx.fillRect(x + w * 0.3, y + h * 0.77, w * 0.16, h * 0.23);
    ctx.restore();
    return;
  }

  if (input.kind === 'image') {
    const grad = ctx.createLinearGradient(x, y, x + w, y + h);
    grad.addColorStop(0, '#0E1726');
    grad.addColorStop(0.55, '#19283D');
    grad.addColorStop(1, '#0F1926');
    ctx.fillStyle = grad;
    ctx.fillRect(x, y, w, h);

    // Subtle broadcast studio grid lines
    ctx.strokeStyle = 'rgba(148, 163, 184, 0.11)';
    ctx.lineWidth = 1;
    const step = Math.max(12, Math.round(w / 14));
    for (let gx = x; gx < x + w; gx += step) {
      ctx.beginPath();
      ctx.moveTo(gx, y);
      ctx.lineTo(gx, y + h);
      ctx.stroke();
    }
    for (let gy = y; gy < y + h; gy += step) {
      ctx.beginPath();
      ctx.moveTo(x, gy);
      ctx.lineTo(x + w, gy);
      ctx.stroke();
    }

    // Architectural geometric motif
    ctx.strokeStyle = 'rgba(59, 130, 246, 0.32)';
    ctx.lineWidth = Math.max(1, w * 0.004);
    ctx.strokeRect(x + w * 0.08, y + h * 0.12, w * 0.84, h * 0.76);
    ctx.fillStyle = 'rgba(232, 238, 245, 0.7)';
    ctx.font = `600 ${Math.max(8, Math.round(h * 0.075))}px "Plus Jakarta Sans", sans-serif`;
    ctx.textAlign = 'center';
    ctx.fillText('OXIDEMIX STUDIO', x + w / 2, y + h * 0.48);
    ctx.fillStyle = 'rgba(148, 163, 184, 0.65)';
    ctx.font = `400 ${Math.max(6, Math.round(h * 0.045))}px "JetBrains Mono", monospace`;
    ctx.fillText('1920x1080 · STATIC STAGE', x + w / 2, y + h * 0.58);
    ctx.textAlign = 'left';
    ctx.restore();
    return;
  }

  // Camera, NDI/SRT, or Video Roll procedural scenes
  if (input.colorKey.enabled) {
    // Keyed scene: subtle dark checkerboard if chroma key is active (shows keyed transparency)
    const cell = Math.max(6, Math.round(w / 22));
    for (let cy = y; cy < y + h; cy += cell) {
      for (let cx = x; cx < x + w; cx += cell) {
        const even = ((Math.floor((cx - x) / cell) + Math.floor((cy - y) / cell)) % 2) === 0;
        ctx.fillStyle = even ? '#182230' : '#0E151E';
        ctx.fillRect(cx, cy, cell, cell);
      }
    }
    // Slight residual green halo reduced by tolerance
    const alphaSpill = Math.max(0.05, 0.35 - input.colorKey.spill * 0.003);
    ctx.fillStyle = `hsla(${input.colorKey.hue}, 70%, 38%, ${alphaSpill})`;
    ctx.fillRect(x, y, w, h);
  } else {
    const bgGrad = ctx.createLinearGradient(x, y, x, y + h);
    if (input.kind === 'video_list') {
      const shift = Math.sin(t * 0.9) * 0.08;
      bgGrad.addColorStop(0, '#1B1926');
      bgGrad.addColorStop(Math.max(0.1, Math.min(0.9, 0.5 + shift)), '#2B2230');
      bgGrad.addColorStop(1, '#12151C');
    } else if (input.kind === 'ndi_srt') {
      bgGrad.addColorStop(0, '#151B28');
      bgGrad.addColorStop(1, '#1D293B');
    } else if (input.index === 2) {
      bgGrad.addColorStop(0, '#13202E');
      bgGrad.addColorStop(1, '#1C2E42');
    } else {
      bgGrad.addColorStop(0, '#111A26');
      bgGrad.addColorStop(1, '#1B2838');
    }
    ctx.fillStyle = bgGrad;
    ctx.fillRect(x, y, w, h);
  }

  // Soft studio rim lighting arc
  const drift = Math.sin(t * 0.7 + input.index) * w * 0.03;
  const glow = ctx.createRadialGradient(
    x + w * 0.5 + drift,
    y + h * 0.32,
    w * 0.04,
    x + w * 0.5 + drift,
    y + h * 0.38,
    w * 0.45
  );
  glow.addColorStop(0, `${input.accentColor}44`);
  glow.addColorStop(1, 'transparent');
  ctx.fillStyle = glow;
  ctx.fillRect(x, y, w, h);

  // Studio desk / presenter silhouette matching camera shot
  if (input.kind === 'camera' || input.kind === 'ndi_srt') {
    const isTight = input.index === 2 || input.kind === 'ndi_srt';
    const cx = x + w * 0.5;
    const bob = Math.sin(t * 1.4 + input.index) * (h * 0.006);

    // Desk line
    ctx.fillStyle = 'rgba(11, 15, 20, 0.72)';
    ctx.fillRect(x, y + h * (isTight ? 0.84 : 0.74), w, h * 0.26);
    ctx.fillStyle = `${input.accentColor}88`;
    ctx.fillRect(x, y + h * (isTight ? 0.84 : 0.74), w, Math.max(1.5, h * 0.008));

    // Studio background monitors for Wide Shot
    if (!isTight && !input.colorKey.enabled) {
      ctx.fillStyle = 'rgba(15, 23, 42, 0.8)';
      ctx.strokeStyle = 'rgba(148, 163, 184, 0.22)';
      ctx.lineWidth = 1;
      ctx.fillRect(x + w * 0.12, y + h * 0.22, w * 0.24, h * 0.32);
      ctx.strokeRect(x + w * 0.12, y + h * 0.22, w * 0.24, h * 0.32);
      ctx.fillRect(x + w * 0.64, y + h * 0.22, w * 0.24, h * 0.32);
      ctx.strokeRect(x + w * 0.64, y + h * 0.22, w * 0.24, h * 0.32);
    }

    // Presenter silhouette
    const headR = h * (isTight ? 0.13 : 0.085);
    const headY = y + h * (isTight ? 0.42 : 0.46) + bob;
    ctx.fillStyle = input.colorKey.enabled ? '#2D3748' : '#263447';
    ctx.beginPath();
    ctx.arc(cx, headY, headR, 0, Math.PI * 2);
    ctx.fill();

    // Shoulders
    ctx.beginPath();
    ctx.ellipse(
      cx,
      headY + headR * 2.15,
      headR * (isTight ? 2.1 : 1.9),
      headR * 1.45,
      0,
      Math.PI,
      0
    );
    ctx.fill();

    // Subtle rim highlight on presenter
    ctx.strokeStyle = `${input.accentColor}99`;
    ctx.lineWidth = Math.max(1, w * 0.004);
    ctx.beginPath();
    ctx.arc(cx, headY, headR, Math.PI * 1.15, Math.PI * 1.85);
    ctx.stroke();

    // Secondary presenter for Wide Shot
    if (!isTight && !input.colorKey.enabled) {
      const lx = x + w * 0.3;
      const rx = x + w * 0.7;
      [lx, rx].forEach((px, idx) => {
        ctx.fillStyle = '#1E2938';
        ctx.beginPath();
        ctx.arc(px, y + h * 0.5 + (idx === 0 ? bob : -bob), h * 0.062, 0, Math.PI * 2);
        ctx.fill();
        ctx.beginPath();
        ctx.ellipse(px, y + h * 0.66, h * 0.11, h * 0.09, 0, Math.PI, 0);
        ctx.fill();
      });
    }
  } else if (input.kind === 'video_list') {
    // Animated motion graphic bars for VT Intro Loop
    const barCount = 12;
    const bw = (w * 0.64) / barCount;
    const startX = x + w * 0.18;
    const baseY = y + h * 0.58;
    for (let i = 0; i < barCount; i++) {
      const amp = (Math.sin(t * 2.8 + i * 0.6) * 0.5 + 0.5) * h * 0.28 + h * 0.06;
      ctx.fillStyle = i % 2 === 0 ? '#D97706' : '#F59E0B99';
      ctx.fillRect(startX + i * bw, baseY - amp, bw * 0.72, amp);
    }
    ctx.fillStyle = 'rgba(232,238,245,0.85)';
    ctx.font = `600 ${Math.max(8, Math.round(h * 0.065))}px "JetBrains Mono", monospace`;
    ctx.textAlign = 'center';
    const secs = Math.floor(t % 60);
    const ms = Math.floor((t % 1) * 100);
    ctx.fillText(
      `VT 00:${String(secs).padStart(2, '0')}.${String(ms).padStart(2, '0')}`,
      x + w / 2,
      y + h * 0.74
    );
    ctx.textAlign = 'left';
  }

  // Subtle safe-area guides on full monitors (not compact thumbnails)
  if (!compact && depth === 0) {
    ctx.strokeStyle = 'rgba(232, 238, 245, 0.14)';
    ctx.lineWidth = 1;
    ctx.setLineDash([4, 4]);
    ctx.strokeRect(x + w * 0.05, y + h * 0.05, w * 0.9, h * 0.9);
    ctx.setLineDash([]);

    // Small honest simulation watermark corner label
    ctx.fillStyle = 'rgba(11, 15, 20, 0.68)';
    ctx.fillRect(x + w * 0.025, y + h * 0.035, Math.min(w * 0.5, 195), Math.max(16, h * 0.075));
    ctx.fillStyle = '#CBD5E1';
    ctx.font = `500 ${Math.max(8, Math.round(h * 0.034))}px "JetBrains Mono", monospace`;
    ctx.textBaseline = 'middle';
    ctx.fillText(
      `${input.index}. ${input.name.slice(0, 18)} · SIM`,
      x + w * 0.038,
      y + h * 0.073
    );

    if (input.colorKey.enabled) {
      ctx.fillStyle = 'rgba(22, 163, 74, 0.85)';
      ctx.fillRect(x + w - 92, y + h * 0.035, 78, Math.max(16, h * 0.07));
      ctx.fillStyle = '#FFFFFF';
      ctx.font = `600 ${Math.max(8, Math.round(h * 0.03))}px "JetBrains Mono", monospace`;
      ctx.fillText('KEY ON', x + w - 76, y + h * 0.07);
    }
  }

  ctx.restore();

  // Outer border stroke if configured
  if (input.border.width > 0) {
    ctx.save();
    drawRoundedRectPath(ctx, x, y, w, h, rad);
    ctx.strokeStyle = input.border.color;
    ctx.lineWidth = Math.max(1, (input.border.width / 16) * (compact ? 4 : 10));
    ctx.stroke();
    ctx.restore();
  }
}

function drawOverlayLayer(
  ctx: CanvasRenderingContext2D,
  ov: OverlayChannel,
  allInputs: InputItem[],
  w: number,
  h: number,
  t: number
) {
  if (!ov.active || !ov.inputId) return;
  const inp = allInputs.find((i) => i.id === ov.inputId);
  if (!inp) return;

  ctx.save();
  ctx.globalAlpha = Math.max(0, Math.min(1, ov.alpha));

  if (ov.mode === 'fullscreen') {
    drawSingleInput(ctx, inp, allInputs, 0, 0, w, h, t, true, false);
  } else {
    const px = (ov.pipRect.x / 100) * w;
    const py = (ov.pipRect.y / 100) * h;
    const pw = (ov.pipRect.w / 100) * w;
    const ph = (ov.pipRect.h / 100) * h;
    const rad = ov.border.radius > 0 ? (ov.border.radius / 32) * Math.min(pw, ph) * 0.2 : 0;

    ctx.save();
    drawRoundedRectPath(ctx, px, py, pw, ph, rad);
    ctx.clip();
    drawSingleInput(ctx, inp, allInputs, px, py, pw, ph, t, inp.kind === 'title', true);
    ctx.restore();

    if (ov.border.width > 0) {
      drawRoundedRectPath(ctx, px, py, pw, ph, rad);
      ctx.strokeStyle = ov.border.color;
      ctx.lineWidth = Math.max(1, (ov.border.width / 16) * 8);
      ctx.stroke();
    }

    // Quiet overlay index tag on PIP corner
    ctx.fillStyle = 'rgba(37, 99, 235, 0.9)';
    ctx.fillRect(px + 4, py + 4, 34, 14);
    ctx.fillStyle = '#FFFFFF';
    ctx.font = '600 9px "JetBrains Mono", monospace';
    ctx.textBaseline = 'middle';
    ctx.fillText(`OVL${ov.channel}`, px + 8, py + 11);
  }

  ctx.restore();
}

export function FeedCanvas({
  input,
  allInputs,
  overlays,
  transition,
  secondaryInput,
  animate = false,
  className = '',
  compact = false,
}: FeedCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    const w = compact ? 320 : 640;
    const h = compact ? 180 : 360;
    canvas.width = w;
    canvas.height = h;

    let rafId = 0;
    let lastDraw = 0;

    const renderFrame = (timeMs: number) => {
      const t = timeMs / 1000;
      ctx.clearRect(0, 0, w, h);

      const inTransition =
        transition && transition.inFlight && secondaryInput && transition.progress > 0;

      if (inTransition && secondaryInput && transition) {
        const p = Math.max(0, Math.min(1, transition.progress));
        if (transition.type === 'wipe') {
          drawSingleInput(ctx, input, allInputs, 0, 0, w, h, t, false, compact);
          ctx.save();
          ctx.beginPath();
          ctx.rect(0, 0, w * p, h);
          ctx.clip();
          drawSingleInput(ctx, secondaryInput, allInputs, 0, 0, w, h, t, false, compact);
          ctx.restore();
          ctx.fillStyle = '#E8EEF5';
          ctx.fillRect(w * p - 1.5, 0, 3, h);
        } else if (transition.type === 'stinger') {
          const showingNext = p >= 0.5;
          drawSingleInput(
            ctx,
            showingNext ? secondaryInput : input,
            allInputs,
            0,
            0,
            w,
            h,
            t,
            false,
            compact
          );
          // Geometric stinger sweep curtain crossing at midpoint
          const sweepX = (p * 1.6 - 0.3) * w;
          const bandW = w * 0.34;
          ctx.save();
          ctx.fillStyle = '#18212C';
          ctx.beginPath();
          ctx.moveTo(sweepX - bandW * 0.25, 0);
          ctx.lineTo(sweepX + bandW, 0);
          ctx.lineTo(sweepX + bandW * 0.75, h);
          ctx.lineTo(sweepX - bandW * 0.5, h);
          ctx.closePath();
          ctx.fill();
          ctx.fillStyle = '#D97706';
          ctx.fillRect(sweepX + bandW * 0.35, 0, 6, h);
          ctx.restore();
        } else if (transition.type === 'merge') {
          drawSingleInput(ctx, input, allInputs, 0, 0, w, h, t, false, compact);
          ctx.save();
          ctx.globalAlpha = p;
          const scale = 0.94 + p * 0.06;
          const sw = w * scale;
          const sh = h * scale;
          drawSingleInput(
            ctx,
            secondaryInput,
            allInputs,
            (w - sw) / 2,
            (h - sh) / 2,
            sw,
            sh,
            t,
            false,
            compact
          );
          ctx.restore();
        } else {
          // Fade cross-dissolve
          drawSingleInput(ctx, input, allInputs, 0, 0, w, h, t, false, compact);
          ctx.save();
          ctx.globalAlpha = p;
          drawSingleInput(ctx, secondaryInput, allInputs, 0, 0, w, h, t, false, compact);
          ctx.restore();
        }
      } else {
        drawSingleInput(ctx, input, allInputs, 0, 0, w, h, t, false, compact);
      }

      if (overlays && overlays.length > 0) {
        for (const ov of overlays) {
          drawOverlayLayer(ctx, ov, allInputs, w, h, t);
        }
      }
    };

    if (!animate) {
      // Single lightweight render for thumbnails (zero idle CPU cost)
      renderFrame(2400 + input.index * 550);
      return;
    }

    const loop = (now: number) => {
      // Cap procedural canvas refresh at ~24fps to stay lightweight on laptops
      if (now - lastDraw >= 42) {
        renderFrame(now);
        lastDraw = now;
      }
      rafId = requestAnimationFrame(loop);
    };
    rafId = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(rafId);
  }, [input, allInputs, overlays, transition, secondaryInput, animate, compact]);

  return (
    <canvas
      ref={canvasRef}
      className={`block w-full h-full object-cover bg-[#080B0F] ${className}`}
      aria-label={`Simulated feed: ${input.name}`}
    />
  );
}
