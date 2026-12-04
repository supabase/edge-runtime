// Creates a user worker for the same service twice and reports whether each
// `create()` booted a new worker or handed back the running one.

Deno.serve(async () => {
  const create = () =>
    EdgeRuntime.userWorkers.create({
      servicePath: "./test_cases/empty-response",
      memoryLimitMb: 150,
      workerTimeoutMs: 60 * 1000,
      noModuleCache: false,
      envVars: [],
    });

  const first = await create();
  const second = await create();

  return Response.json({
    first: first.reused,
    second: second.reused,
    sameKey: first.key === second.key,
  });
});
