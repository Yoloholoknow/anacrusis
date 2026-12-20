<!-- What moves behind the words: the cover's colours drifting slowly, and the
     song's Canvas clip over them when it has one. -->
<script lang="ts">
  import type { Canvas } from '../backend/types';
  import { borderInset } from './trim';

  let { cover, clip, playing, onfail }: { cover: string | null; clip: Canvas | null; playing: boolean; onfail: (url: string) => void } = $props();

  // Drawn tiny and stretched by the compositor: the stretching is the blur, so a
  // frame costs a few thousand pixels instead of a full-window filter.
  const WIDTH = 128;
  const HEIGHT = 72;
  const FRAME_MS = 50;
  /** Copies of the cover: centre, size, turns per second and starting angle. */
  const BLOBS = [
    { x: 0.2, y: 0.25, size: 1.1, speed: 0.021, phase: 0 },
    { x: 0.82, y: 0.75, size: 1.0, speed: -0.016, phase: 2.1 },
    { x: 0.7, y: 0.1, size: 0.75, speed: 0.029, phase: 4.2 },
    { x: 0.25, y: 0.9, size: 0.7, speed: -0.025, phase: 1.2 },
  ];

  const still = window.matchMedia('(prefers-reduced-motion: reduce)');
  let surface = $state<HTMLCanvasElement>();
  let ghost = $state<HTMLCanvasElement>();
  let painted: HTMLCanvasElement | null = null;
  let video = $state<HTMLVideoElement>();
  let source = $state.raw<HTMLCanvasElement | null>(null);
  let elapsed = 0;

  const buffer = (width: number, height: number) => Object.assign(document.createElement('canvas'), { width, height });
  const soft = [buffer(WIDTH / 4, HEIGHT / 4), buffer(WIDTH / 8, HEIGHT / 8)];

  // The cover, shrunk until only its colours are left.
  $effect(() => {
    if (!cover) return void (source = null);
    let stale = false;
    const image = new Image();
    image.onload = () => {
      if (stale) return;
      // Down to a handful of colours, then back up a doubling at a time: one
      // big stretch would leave creases where the few pixels meet.
      let step: CanvasImageSource = image;
      for (const size of [48, 5, 10, 20, 40, 80]) {
        const next = buffer(size, size);
        next.getContext('2d')!.drawImage(step, 0, 0, size, size);
        step = next;
      }
      source = step as HTMLCanvasElement;
    };
    image.src = cover;
    return () => (stale = true);
  });

  function paint(context: CanvasRenderingContext2D, image: HTMLCanvasElement) {
    context.fillStyle = '#1b1c28';
    context.fillRect(0, 0, WIDTH, HEIGHT);
    context.drawImage(image, 0, 0, WIDTH, HEIGHT);
    for (const blob of BLOBS) {
      const turn = blob.phase + elapsed * blob.speed * Math.PI * 2;
      const size = blob.size * WIDTH;
      context.save();
      context.translate(blob.x * WIDTH + Math.sin(turn * 1.7) * WIDTH * 0.14, blob.y * HEIGHT + Math.cos(turn * 1.3) * HEIGHT * 0.16);
      context.rotate(turn);
      context.globalAlpha = 0.7;
      context.drawImage(image, -size / 2, -size / 2, size, size);
      context.restore();
    }
    // Soften the copies' edges: shrink the frame and stretch it back in steps.
    const [quarter, eighth] = soft;
    quarter.getContext('2d')!.drawImage(surface!, 0, 0, quarter.width, quarter.height);
    eighth.getContext('2d')!.drawImage(quarter, 0, 0, eighth.width, eighth.height);
    quarter.getContext('2d')!.drawImage(eighth, 0, 0, quarter.width, quarter.height);
    context.drawImage(quarter, 0, 0, WIDTH, HEIGHT);
  }

  $effect(() => {
    const context = surface?.getContext('2d');
    const image = source;
    if (!context) return;
    if (!image) return void context.clearRect(0, 0, WIDTH, HEIGHT);
    // A new cover: hold the old frame on top and let it dissolve.
    if (painted && painted !== image && ghost && surface && !still.matches) {
      ghost.getContext('2d')!.drawImage(surface, 0, 0);
      ghost.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 800, easing: 'ease-in-out' });
    }
    painted = image;
    paint(context, image);
    // A clip on top hides most of this; holding still saves the work.
    if (!playing || clip || still.matches) return;
    let handle = 0;
    let last = performance.now();
    const step = (now: number) => {
      handle = requestAnimationFrame(step);
      if (now - last < FRAME_MS) return;
      elapsed += Math.min(now - last, 200) / 1000;
      last = now;
      paint(context, image);
    };
    handle = requestAnimationFrame(step);
    return () => cancelAnimationFrame(handle);
  });

  // The clip is read back to find a baked-in border, which needs CORS. A host
  // that refuses it still plays; its clip is just not trimmed.
  let unreadable = $state<string | null>(null);
  let trim = $state({ url: '', inset: 0 });
  const zoom = $derived(clip && trim.url === clip.url && trim.inset ? 1 / (1 - 2 * trim.inset) : null);
  const cors = $derived(clip && unreadable === clip.url ? undefined : 'anonymous');
  const failed = (url: string) => {
    if (unreadable === url) onfail(url);
    else unreadable = url;
  };

  // The first frame may be a fade-in, so a clip gets one more look once it is
  // under way.
  let looked = '';
  function lookAgain(media: HTMLVideoElement, url: string) {
    if (media.currentTime <= 1 || looked === url) return;
    looked = url;
    measure(media, url);
  }

  function measure(media: HTMLVideoElement | HTMLImageElement, url: string) {
    if (trim.url === url && trim.inset) return;
    const sample = buffer(90, 160);
    const context = sample.getContext('2d', { willReadFrequently: true })!;
    context.drawImage(media, 0, 0, sample.width, sample.height);
    try {
      trim = { url, inset: borderInset(context.getImageData(0, 0, sample.width, sample.height).data, sample.width, sample.height) };
    } catch {
      // Tainted: nothing to measure.
    }
  }

  $effect(() => {
    if (!video || !clip) return;
    // A refused autoplay leaves the first frame up, which is fine.
    if (playing && !still.matches) video.play()?.catch(() => {});
    else video.pause();
  });
</script>

<div class={['backdrop', { clipped: clip }]} aria-hidden="true" data-testid="backdrop">
  <canvas bind:this={surface} width={WIDTH} height={HEIGHT}></canvas>
  <canvas class="ghost" bind:this={ghost} width={WIDTH} height={HEIGHT}></canvas>
  {#if clip}
    {#key `${clip.url} ${unreadable === clip.url}`}
      <div class="clip" data-testid="canvas-clip">
        {#if clip.video}
          <video bind:this={video} crossorigin={cors} src={clip.url} muted loop autoplay playsinline
            style:scale={zoom} onerror={() => failed(clip.url)}
            onloadeddata={(e) => measure(e.currentTarget, clip.url)}
            ontimeupdate={(e) => lookAgain(e.currentTarget, clip.url)}></video>
        {:else}
          <img crossorigin={cors} src={clip.url} alt="" style:scale={zoom} onerror={() => failed(clip.url)}
            onload={(e) => measure(e.currentTarget as HTMLImageElement, clip.url)} />
        {/if}
      </div>
    {/key}
  {/if}
</div>

<style>
  .backdrop {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    background: #1b1c28;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    -webkit-filter: saturate(1.9);
    filter: saturate(1.9);
  }
  .ghost {
    opacity: 0;
  }
  /* Dimmed enough that white text always reads. */
  .backdrop::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(160deg, rgb(8 9 14 / 0.3), rgb(8 9 14 / 0.5));
  }
  .clip {
    position: absolute;
    inset: 0;
    overflow: hidden;
    animation: arrive 0.6s var(--ease);
  }
  .clip video,
  .clip img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  /* Narrow: the clip fills the view and the words sit on it, so dim it well. */
  .clipped::after {
    z-index: 1;
    background: linear-gradient(rgb(8 9 14 / 0.6), rgb(8 9 14 / 0.6));
  }
  /* Wide: the clip stands on the left and fades into the colours. */
  @container (min-width: 760px) {
    .clip {
      right: 48%;
      -webkit-mask-image: linear-gradient(90deg, #000 55%, transparent 96%);
      mask-image: linear-gradient(90deg, #000 55%, transparent 96%);
    }
    .clipped::after {
      background: linear-gradient(90deg, transparent 30%, rgb(8 9 14 / 0.42) 55%), linear-gradient(transparent 62%, rgb(8 9 14 / 0.6));
    }
  }
  @keyframes arrive {
    from { opacity: 0; }
  }
</style>
