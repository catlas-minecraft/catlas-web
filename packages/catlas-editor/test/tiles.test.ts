import { afterEach, expect, test, vi } from "vite-plus/test";
import { TileCanvasLayer } from "../src/lib/editor/tiles";
import { getInitialTransform } from "../src/lib/editor/util";

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

// Observe the real tile loop and drawImage rectangles without fetching tile images.
test.each([1024, 1025])("initial tile boundaries at viewport width %i", (width) => {
  vi.useFakeTimers();
  const drawImage =
    vi.fn<(image: HTMLImageElement, x: number, y: number, w: number, h: number) => void>();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    setTransform: vi.fn(),
    clearRect: vi.fn(),
    drawImage,
  } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal(
    "Image",
    class {
      complete = true;
      naturalWidth = 512;
    },
  );
  const root = document.createElement("div");
  const size = { width, height: 512 };
  vi.spyOn(root, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, width, size.height));
  const layer = new TileCanvasLayer(root, "{x}.{y}");
  try {
    layer.setTransform(getInitialTransform(size));
    vi.advanceTimersToNextFrame();
    const row = drawImage.mock.calls.filter(([, , y]) => y === 256);
    expect(row.map(([image]) => image.src)).toEqual(
      width === 1024 ? ["-1.0", "0.0"] : ["-2.0", "-1.0", "0.0", "1.0"],
    );
    const bounds = row.map(([, x, , w]) => [x, x + w]);
    expect(bounds).toEqual(
      width === 1024
        ? [
            [0, 512],
            [512, 1024],
          ]
        : [
            [-512, 1],
            [0, 513],
            [512, 1025],
            [1024, 1537],
          ],
    );
  } finally {
    layer.destroy();
  }
});
