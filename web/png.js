// Makes a PNG of each picture it is sent. A worker encodes at once, while the page's own thread
// encodes in idle time, and waits seconds for it when there is none.
onmessage = async ({ data: picture, ports: [reply] }) => {
  // Always answers, as the page waits for it.
  try {
    const canvas = new OffscreenCanvas(picture.width, picture.height);
    canvas.getContext("bitmaprenderer").transferFromImageBitmap(picture);
    reply.postMessage(await canvas.convertToBlob());
  } catch {
    reply.postMessage(null);
  }
};
