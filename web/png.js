// Makes a PNG of each picture it is sent. A worker encodes at once, while the page's own thread
// encodes in idle time, and waits seconds for it when there is none.
let canvas = null;
let renderer = null;

onmessage = async ({ data: picture, ports: [reply] }) => {
  // Always answers, as the page waits for it.
  try {
    if (!canvas || canvas.width !== picture.width || canvas.height !== picture.height) {
      canvas = new OffscreenCanvas(picture.width, picture.height);
      renderer = canvas.getContext("bitmaprenderer");
    }
    renderer.transferFromImageBitmap(picture);
    reply.postMessage(await canvas.convertToBlob());
  } catch {
    reply.postMessage(null);
  }
};
