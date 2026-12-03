// Reading the pairing code with the camera, where the browser can detect QR codes.

/** Whether this browser can read a QR code from the camera. */
export function canScan() {
  return 'BarcodeDetector' in window && typeof navigator.mediaDevices?.getUserMedia === 'function';
}

const INTERVAL = 250;

/**
 * Shows the camera in `video` and calls `found` with the text of the first QR
 * code it sees. Returns what stops the camera.
 * @param {HTMLVideoElement} video
 * @param {(text: string) => void} found
 * @param {(message: string) => void} failed
 * @returns {Promise<() => void>}
 */
export async function scan(video, found, failed) {
  const Detector = /** @type {any} */ (window).BarcodeDetector;
  const detector = new Detector({ formats: ['qr_code'] });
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
    const codes = await detector.detect(video).catch(() => []);
    const text = codes.find((/** @type {{ rawValue?: string }} */ code) => code.rawValue)?.rawValue;
    if (text) found(text);
    else setTimeout(look, INTERVAL);
  };
  look();
  return stop;
}
