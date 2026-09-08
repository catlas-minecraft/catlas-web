import type { FeatureTags } from "./types.ts";

export type RailwayLineStyle = {
  readonly color: string;
  readonly weight: number;
  readonly opacity: number;
};

const DEFAULT_RAILWAY_COLOR = "#64748b";
const DEFAULT_RAILWAY_WEIGHT = 4;
const DEFAULT_RAILWAY_OPACITY = 1;

const isHexColor = (value: string): boolean => /^#[0-9a-f]{3}(?:[0-9a-f]{3})?$/i.test(value);

const numberFromTag = (value: string | undefined): number | null => {
  if (value === undefined || value.trim() === "") return null;
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : null;
};

const clamp = (value: number, minimum: number, maximum: number): number =>
  Math.min(maximum, Math.max(minimum, value));

export const isRailwayLine = (tags: FeatureTags): boolean =>
  tags.railway === "rail" || tags.railway === "subway";

export const railwayLineStyleForTags = (tags: FeatureTags): RailwayLineStyle => {
  const taggedColor = tags.colour ?? tags["source:color"];
  const weight = numberFromTag(tags["source:weight"]);
  const opacity = numberFromTag(tags["source:opacity"]);

  return {
    color: taggedColor && isHexColor(taggedColor) ? taggedColor : DEFAULT_RAILWAY_COLOR,
    weight: weight === null ? DEFAULT_RAILWAY_WEIGHT : clamp(weight, 2, 8),
    opacity: opacity === null ? DEFAULT_RAILWAY_OPACITY : clamp(opacity, 0.35, 1),
  };
};

/**
 * Adds the small OSM-compatible tag vocabulary used by the railway features.
 * Existing source tags and user-entered canonical values are left intact.
 */
export const canonicalRailwayTagsForSource = (tags: FeatureTags): FeatureTags => {
  const next = { ...tags };
  const sourceLayer = tags["source:layer"];
  const sourceKind = tags["source:kind"];

  if (sourceLayer === "station") {
    if (!Object.hasOwn(next, "railway")) next.railway = "station";
  } else if (sourceLayer === "subway") {
    if (!Object.hasOwn(next, "railway")) next.railway = "station";
    if (!Object.hasOwn(next, "station")) next.station = "subway";
  }

  if (sourceKind === "railroad-line") {
    if (!Object.hasOwn(next, "railway")) next.railway = "rail";
    if (!Object.hasOwn(next, "colour") && tags["source:color"]) {
      next.colour = tags["source:color"];
    }
  }

  return next;
};
