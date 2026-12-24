import { createFeatureRegistry } from "@catlas/features";
import type { Viewport } from "@catlas/api-client";
import { afterEach, beforeEach, describe, expect, test, vi } from "vite-plus/test";
import { CatlasEditor } from "../src/lib/editor";
import { createEditorApi, type EditorApiService } from "../src/lib/editor/api-client";
import { History } from "../src/lib/editor/history";
import * as validation from "../src/lib/editor/validation";

vi.mock("../src/lib/editor/api-client", () => ({ createEditorApi: vi.fn() }));
vi.mock("../src/lib/editor/tiles", () => ({
  TileCanvasLayer: class {
    resize() {}
    setTransform() {}
    destroy() {}
  },
}));

const registry = createFeatureRegistry({
  schemaVersion: "1.0.0",
  defaultLocale: "en",
  categories: [{ id: "place", displayName: { en: "Place" } }],
  features: [
    {
      id: "place.base",
      displayName: { en: "Base" },
      category: "place",
      appliesTo: ["node"],
      match: { tags: { place: "base" } },
      editor: {
        fields: [{ type: "text", tag: "name", label: { en: "Name" }, required: true }],
      },
    },
  ],
});

const viewport: Viewport = {
  nodes: [
    {
      id: 1,
      version: 1,
      geom: { x: 0, y: 0, z: 0 },
      tags: { place: "base", name: "Home" },
      deletedAt: null,
      changesetId: 1,
    },
  ],
  ways: [],
  wayNodes: [],
  relations: [],
  relationMembers: [],
};

const createApi = () =>
  ({
    getSession: vi.fn(async () => ({ user: { id: 1, userId: "editor", username: "Editor" } })),
    getAuthConfig: vi.fn(async () => ({ oidcEnabled: false, developerAuthEnabled: false })),
    createSession: vi.fn<EditorApiService["createSession"]>(),
    deleteSession: vi.fn(async () => {}),
    loadViewport: vi.fn(async () => viewport),
    listChangesets: vi.fn<EditorApiService["listChangesets"]>(),
    save: vi.fn<EditorApiService["save"]>(),
  }) satisfies EditorApiService;

describe("editor snapshots", () => {
  let api: ReturnType<typeof createApi>;
  let editor: CatlasEditor;
  let root: HTMLDivElement;
  let overlay: SVGSVGElement;

  beforeEach(async () => {
    vi.useFakeTimers();
    api = createApi();
    vi.mocked(createEditorApi).mockReturnValue(api);
    root = document.createElement("div");
    vi.spyOn(root, "getBoundingClientRect").mockReturnValue(new DOMRect(0, 0, 800, 600));
    document.body.append(root);
    editor = new CatlasEditor(root, {
      worldSlug: "test",
      tileUrl: "/tiles/{x}.{y}.gif",
      featureRegistry: registry,
    });
    overlay = root.querySelector("svg")!;
    // Happy DOM's SVG geometry is incomplete; use D3's bounding-rect fallback.
    Object.defineProperties(overlay, {
      createSVGPoint: { value: undefined },
      clientLeft: { value: 0 },
      clientTop: { value: 0 },
    });
    await vi.waitFor(() => {
      expect(editor.getSnapshot().loading).toBe(false);
      expect(editor.getSnapshot().auth.status).toBe("authenticated");
    });
  });

  afterEach(() => {
    editor.dispose();
    root.remove();
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  const moveCursor = (clientX: number, clientY: number) => {
    overlay.dispatchEvent(new PointerEvent("pointermove", { pointerId: 1, clientX, clientY }));
  };

  test("publishes only the latest cursor position per frame without recomputing editor state", () => {
    const snapshot = editor.getSnapshot();
    const onState = vi.fn();
    const onCursor = vi.fn();
    editor.subscribe(onState);
    editor.subscribeCursor(onCursor);
    const validateGraph = vi.spyOn(validation, "validateGraph");
    const validateFields = vi.spyOn(validation, "validateFeatureFields");
    const isDirty = vi.spyOn(History.prototype, "isDirty");

    moveCursor(410, 320);
    moveCursor(430, 340);
    expect(editor.getCursorSnapshot()).toBeNull();
    expect(onCursor).not.toHaveBeenCalled();

    vi.advanceTimersToNextFrame();

    expect(editor.getCursorSnapshot()).toEqual({ x: 30, y: 0, z: 40 });
    expect(onCursor).toHaveBeenCalledTimes(1);
    expect(onState).not.toHaveBeenCalled();
    expect(editor.getSnapshot()).toBe(snapshot);
    expect(validateGraph).not.toHaveBeenCalled();
    expect(validateFields).not.toHaveBeenCalled();
    expect(isDirty).not.toHaveBeenCalled();
  });

  test("keeps unchanged cursor snapshots stable and clears coordinates on pointer leave", () => {
    const onCursor = vi.fn();
    const unsubscribe = editor.subscribeCursor(onCursor);
    moveCursor(410, 320);
    vi.advanceTimersToNextFrame();
    const cursor = editor.getCursorSnapshot();

    moveCursor(410, 320);
    vi.advanceTimersToNextFrame();
    expect(editor.getCursorSnapshot()).toBe(cursor);
    expect(onCursor).toHaveBeenCalledTimes(1);

    overlay.dispatchEvent(new PointerEvent("pointerleave"));
    vi.advanceTimersToNextFrame();
    expect(editor.getCursorSnapshot()).toBeNull();
    expect(onCursor).toHaveBeenCalledTimes(2);

    unsubscribe();
    moveCursor(420, 330);
    vi.advanceTimersToNextFrame();
    expect(onCursor).toHaveBeenCalledTimes(2);
  });

  test("reuses validation results when only selection, mode, or authentication changes", async () => {
    const issues = editor.getSnapshot().issues;
    const validateGraph = vi.spyOn(validation, "validateGraph");
    const validateFields = vi.spyOn(validation, "validateFeatureFields");

    editor.select({ type: "node", id: 1 });
    editor.setMode("draw-line");
    await editor.logout();

    expect(editor.getSnapshot()).toMatchObject({
      selection: { type: "node", id: 1 },
      mode: "draw-line",
      auth: { status: "anonymous" },
    });
    expect(editor.getSnapshot().issues).toBe(issues);
    expect(validateGraph).not.toHaveBeenCalled();
    expect(validateFields).not.toHaveBeenCalled();
  });

  test("refreshes validation after editing, undo, and redo and blocks invalid publication", async () => {
    const validateGraph = vi.spyOn(validation, "validateGraph");
    const validateFields = vi.spyOn(validation, "validateFeatureFields");

    editor.removeEntityTag({ type: "node", id: 1 }, "name");
    expect(editor.getSnapshot().issues).toEqual([
      expect.objectContaining({ message: "name is required for place.base." }),
    ]);
    expect(editor.getSnapshot().dirty).toBe(true);

    editor.undo();
    expect(editor.getSnapshot().issues).toEqual([]);
    expect(editor.getSnapshot().dirty).toBe(false);

    editor.redo();
    const issues = editor.getSnapshot().issues;
    expect(issues).toHaveLength(1);
    expect(validateGraph).toHaveBeenCalledTimes(3);
    expect(validateFields).toHaveBeenCalledTimes(3);

    await editor.save(null);
    expect(editor.getSnapshot().save.status).toBe("error");
    expect(editor.getSnapshot().issues).toBe(issues);
    expect(api.save).not.toHaveBeenCalled();
    expect(validateGraph).toHaveBeenCalledTimes(3);
    expect(validateFields).toHaveBeenCalledTimes(3);
  });

  test("revalidates viewport changes while reusing results for unchanged reloads", async () => {
    const issues = editor.getSnapshot().issues;
    const validateGraph = vi.spyOn(validation, "validateGraph");
    const validateFields = vi.spyOn(validation, "validateFeatureFields");

    editor.reload();
    await vi.waitFor(() => expect(editor.getSnapshot().loading).toBe(false));
    expect(editor.getSnapshot().issues).toBe(issues);
    expect(validateGraph).not.toHaveBeenCalled();
    expect(validateFields).not.toHaveBeenCalled();

    api.loadViewport.mockResolvedValue({
      ...viewport,
      nodes: [{ ...viewport.nodes[0]!, version: 2, tags: { version: "reserved" } }],
    });
    editor.reload();
    await vi.waitFor(() => expect(editor.getSnapshot().loading).toBe(false));

    expect(editor.getSnapshot().issues).toEqual([
      expect.objectContaining({ message: "Tag 'version' is reserved." }),
    ]);
    expect(validateGraph).toHaveBeenCalledTimes(1);
    expect(validateFields).toHaveBeenCalledTimes(1);
  });

  test("cancels pending cursor notifications when disposed", () => {
    const onCursor = vi.fn();
    editor.subscribeCursor(onCursor);
    moveCursor(410, 320);

    editor.dispose();
    vi.advanceTimersToNextFrame();

    expect(onCursor).not.toHaveBeenCalled();
  });
});
