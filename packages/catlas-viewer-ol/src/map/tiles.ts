import ImageTile from "ol/source/ImageTile.js";
import TileGrid from "ol/tilegrid/TileGrid.js";
import TileLayer from "ol/layer/Tile.js";
import { catlasProjection } from "./projection.ts";

export const CATLAS_TILE_SIZE = 512;

export const catlasTileUrl = (urlTemplate: string, x: number, y: number): string =>
  urlTemplate.replaceAll("{z}", "17").replaceAll("{x}", String(x)).replaceAll("{y}", String(y));

export const createCatlasTileLayer = (urlTemplate: string, size = CATLAS_TILE_SIZE) => {
  const source = new ImageTile({
    projection: catlasProjection,
    tileGrid: new TileGrid({
      origin: [0, 0],
      resolutions: [1],
      tileSize: size,
    }),
    // The map projection keeps X positive to the right, so tile X is passed
    // through without a world-coordinate reflection.
    url: (_z, x, y) => catlasTileUrl(urlTemplate, x, y),
    wrapX: false,
    interpolate: false,
    transition: 0,
  });

  return new TileLayer({
    className: "catlas-tile-layer",
    source,
    zIndex: 0,
  });
};
