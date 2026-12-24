import { loadTiles } from "@catlas/api-client";
import { CTileLayer, ViewportLayer, Coordinator, CatlasMap } from "@catlas/leaflet";
import { defaultFeatureRegistry } from "@catlas/features";
import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";

export const Route = createFileRoute("/")({ component: App });

function App() {
  const worlds = useQuery({
    queryKey: ["worlds"],
    queryFn: async () => {
      const response = await fetch("/api/worlds");
      if (!response.ok) throw new Error(`World request failed: ${response.status}`);
      return (await response.json()) as readonly {
        readonly name: string;
        readonly slug: string;
        readonly configUrl?: string;
      }[];
    },
  });

  if (worlds.isPending) return <ViewerStatus>Loading world...</ViewerStatus>;
  if (worlds.isError) return <ViewerStatus>Unable to load worlds.</ViewerStatus>;

  const requestedSlug = new URLSearchParams(window.location.search).get("world");
  const requestedWorld = worlds.data.find((candidate) => candidate.slug === requestedSlug);
  if (requestedSlug && !requestedWorld) {
    return <ViewerStatus>The requested world is unavailable.</ViewerStatus>;
  }
  const world = requestedWorld ?? worlds.data[0];
  if (!world) return <ViewerStatus>No worlds are available.</ViewerStatus>;

  return (
    <CatlasMap className="w-full h-screen">
      <Background url={world.configUrl} />
      <ViewportLayer
        featureRegistry={defaultFeatureRegistry}
        url={`/api/worlds/${encodeURIComponent(world.slug)}/viewport`}
      />
      <Coordinator />
    </CatlasMap>
  );
}
function Background({ url }: { url: string | undefined }) {
  const query = useQuery({
    queryKey: ["config", url],
    enabled: !!url,
    queryFn: ({ signal }) => loadTiles(url!, signal),
  });
  const t = query.data;
  if (query.isError)
    return (
      <button style={{ position: "absolute", zIndex: 1000 }} onClick={() => void query.refetch()}>
        World config failed. Retry
      </button>
    );
  if (!t) return null;
  return (
    <CTileLayer
      key={t.path}
      urlTemplate={t.path.replaceAll("{z}", String(t.maxZoom))}
      tileSize={t.size}
      bounds={[
        [-Infinity, -Infinity],
        [Infinity, Infinity],
      ]}
      minNativeZoom={3}
      maxNativeZoom={3}
      noWrap={true}
      className="pixel-map"
    />
  );
}
function ViewerStatus({ children }: { readonly children: React.ReactNode }) {
  return (
    <main className="grid min-h-screen place-items-center bg-slate-950 p-6 text-sm text-slate-200">
      <p role="status">{children}</p>
    </main>
  );
}
