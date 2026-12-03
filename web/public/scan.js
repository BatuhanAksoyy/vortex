// Reading the pairing code with the camera: with the browser's own detector
// where it has one, else with jsQR, which is loaded only when a scan starts
// (an iPhone's Safari has no detector).

/** Whether this browser can read a QR code from the camera. */
export function canScan() {
  return typeof navigator.mediaDevices?.getUserMedia === 'function';
}

const INTERVAL = 250;
/** Frames are looked at this wide at most: a QR code does not need more, and jsQR is slow on a big picture. */
const LOOK_WIDTH = 640;

/** @returns {Promise<any>} */
function loadJsQR() {
  const loaded = /** @type {any} */ (window).jsQR;
  if (loaded) return Promise.resolve(loaded);
  return new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = '/jsqr.js';
    script.onload = () => resolve(/** @type {any} */ (window).jsQR);
    script.onerror = () => reject(new Error('jsQR did not load'));
    document.head.append(script);
  });
}

/**
 * What reads one frame of `video`: the browser's detector when it knows QR
 * codes, else jsQR on a small copy of the frame.
 * @returns {Promise<(video: HTMLVideoElement) => Promise<string | undefined>>}
 */
async function reader() {
  const Detector = /** @type {any} */ (window).BarcodeDetector;
  const formats = Detector ? await Detector.getSupportedFormats?.().catch(() => []) : [];
  if (Array.isArray(formats) && formats.includes('qr_code')) {
    try {
      const detector = new Detector({ formats: ['qr_code'] });
      return async (video) => {
        const codes = await detector.detect(video).catch(() => []);
        return codes.find((/** @type {{ rawValue?: string }} */ code) => code.rawValue)?.rawValue;
      };
    } catch {
      // Falls through to jsQR.
    }
  }
  const jsQR = await loadJsQR();
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d', { willReadFrequently: true });
  return async (video) => {
    if (!context || !video.videoWidth) return undefined;
    canvas.width = Math.min(LOOK_WIDTH, video.videoWidth);
    canvas.height = Math.round((video.videoHeight * canvas.width) / video.videoWidth);
    context.drawImage(video, 0, 0, canvas.width, canvas.height);
    const frame = context.getImageData(0, 0, canvas.width, canvas.height);
    return jsQR(frame.data, frame.width, frame.height, { inversionAttempts: 'dontInvert' })?.data || undefined;
  };
}

/**
 * Shows the camera in `video` and calls `found` with the text of the first QR
 * code it sees. Returns what stops the camera.
 * @param {HTMLVideoElement} video
 * @param {(text: string) => void} found
 * @param {(message: string) => void} failed
 * @returns {Promise<() => void>}
 */
export async function scan(video, found, failed) {
  /** @type {(video: HTMLVideoElement) => Promise<string | undefined>} */
  let read;
  try {
    read = await reader();
  } catch {
    failed('This browser cannot read QR codes. Enter the link manually.');
    return () => undefined;
  }
  /** @type {MediaStream} */
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment' }, audio: false });
  } catch {
    failed('The camera is not available. Allow it for this app, or enter the link manually.');
    return () => undefined;
  }
  video.srcObject = stream;
  await video.play().catch(() => undefined);
  let stopped = false;
  const stop = () => {
    stopped = true;
    for (const track of stream.getTracks()) track.stop();
    video.srcObject = null;
  };
  const look = async () => {
    if (stopped) return;
    const text = await read(video).catch(() => undefined);
    if (text) found(text);
    else setTimeout(look, INTERVAL);
  };
  look();
  return stop;
}
