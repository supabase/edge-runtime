console.log("otel-console-main started");

Deno.serve(async (req: Request) => {
  const worker = await EdgeRuntime.userWorkers.create({
    servicePath: `./test_cases${new URL(req.url).pathname}`,
    memoryLimitMb: 150,
    workerTimeoutMs: 60 * 1000,
    noModuleCache: false,
    envVars: [],
    otelConfig: { tracing_enabled: true, console: "Capture" },
  });

  return await worker.fetch(req);
});
