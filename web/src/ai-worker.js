import init, { compute_ai_turn } from '../pkg/panzer_engine.js';

let wasmReady = null;

async function ensureInit() {
  if (!wasmReady) {
    wasmReady = init();
  }
  await wasmReady;
}

self.addEventListener('message', async (event) => {
  const { type, state, seed, difficulty, requestId } = event.data || {};
  if (type !== 'COMPUTE_TURN') return;

  try {
    await ensureInit();
    const commands = compute_ai_turn(state, BigInt(seed || 1944), Number(difficulty ?? 1));
    self.postMessage({ type: 'AI_PLAN', requestId, commands: commands || [] });
  } catch (err) {
    self.postMessage({
      type: 'AI_ERROR',
      requestId,
      error: err instanceof Error ? err.message : String(err),
    });
  }
});
