<script lang="ts">
  import type { LogView } from "$lib/api";
  import { parkRefs } from "$lib/exchange";
  import { MySpots as MySpotsWatch } from "$lib/myspots.svelte";
  import MySpots from "./MySpots.svelte";

  /** Who's heard you, on a computer: a park activation's spots (people's, and how many RBN skimmers), as the field
   * view's Activation tab has them. */
  let { view }: { view: LogView } = $props();

  const heard = new MySpotsWatch();
  // By the call and parks as text, which only change when they do (the view is new with every contact).
  const key = $derived(`${view.setup.station.callsign}|${parkRefs(view.setup.sent_number).join(",")}`);
  $effect(() => {
    const [call, list] = key.split("|");
    return heard.watch(call, list ? list.split(",") : []);
  });
  let now = $state(Date.now());
  $effect(() => {
    const id = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(id);
  });
</script>

<MySpots spots={heard.spots} call={view.setup.station.callsign} error={heard.error} loaded={heard.loaded} {now} />
