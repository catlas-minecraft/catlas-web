import { describe, expect, test } from "vite-plus/test";
import {
  canonicalRailwayTagsForSource,
  defaultFeatureRegistry,
  isRailwayLine,
  railwayLineStyleForTags,
} from "../src/index.ts";

describe("railway features", () => {
  test("resolves OSM station and subway station tags to distinct features", () => {
    expect(
      defaultFeatureRegistry.resolve({ kind: "node", tags: { railway: "station" } }).primary?.id,
    ).toBe("transport.station");
    expect(
      defaultFeatureRegistry.resolve({
        kind: "node",
        tags: { railway: "station", station: "subway" },
      }).primary?.id,
    ).toBe("transport.subway_station");
  });

  test("resolves railway line tags and preserves source metadata during migration", () => {
    const sourceTags = {
      name: "テスト本線",
      "source:color": "#4A93FF",
      "source:kind": "railroad-line",
      "source:layer": "railroad",
    };

    expect(canonicalRailwayTagsForSource(sourceTags)).toEqual({
      ...sourceTags,
      colour: "#4A93FF",
      railway: "rail",
    });
    expect(
      defaultFeatureRegistry.resolve({
        kind: "line",
        tags: canonicalRailwayTagsForSource(sourceTags),
      }).primary?.id,
    ).toBe("transport.rail");
  });

  test("uses canonical colour first and keeps existing route styling as fallback", () => {
    expect(isRailwayLine({ railway: "rail" })).toBe(true);
    expect(isRailwayLine({ railway: "subway" })).toBe(true);
    expect(isRailwayLine({ railway: "station" })).toBe(false);
    expect(
      railwayLineStyleForTags({
        colour: "#123456",
        "source:color": "#654321",
        "source:opacity": "0.8",
        "source:weight": "3",
      }),
    ).toEqual({ color: "#123456", opacity: 0.8, weight: 3 });
    expect(railwayLineStyleForTags({ "source:color": "invalid" })).toEqual({
      color: "#64748b",
      opacity: 1,
      weight: 4,
    });
  });
});
