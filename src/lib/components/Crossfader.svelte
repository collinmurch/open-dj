<script lang="ts">
    import Slider from "./Slider.svelte";
    import { syncStore } from "$lib/stores/syncStore";

    const crossfaderValue = $derived($syncStore.crossfaderValue);

    function handleCrossfaderChange(newValue: number) {
        syncStore.setCrossfader(newValue);
    }
</script>

<div class="crossfader-container">
    <Slider
        id="crossfader"
        label="Crossfader"
        orientation="horizontal"
        outputMin={0}
        outputMax={1}
        centerValue={0.5}
        step={0.01}
        value={crossfaderValue}
        onchangeValue={handleCrossfaderChange}
    />
</div>

<style>
    .crossfader-container {
        width: 100%;
        max-width: 50%;
        margin-left: auto;
        margin-right: auto;
        padding: 0;
        margin-top: 0;
    }
</style>
