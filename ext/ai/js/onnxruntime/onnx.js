const core = globalThis.Deno.core;

const ONNX_DEPRECATION_MESSAGE =
  "Built-in ONNX inference is being considered for deprecation. " +
  "If you rely on it, consider moving to an external embeddings or inference API.";

const warnedOnnxEntryPoints = new Set();

/**
 * Warns once per worker per entry point when a model is run, so the user's
 * function logs show which ONNX API they are calling without repeating on
 * every invocation. Creating a session alone does not warn: the main worker
 * creates one to warm the model cache, which is not user usage.
 * @param {string} entryPoint
 */
export function warnOnnxUsage(entryPoint) {
  if (warnedOnnxEntryPoints.has(entryPoint)) {
    return;
  }
  warnedOnnxEntryPoints.add(entryPoint);
  globalThis.console.warn(`${ONNX_DEPRECATION_MESSAGE} (used: ${entryPoint})`);
}
