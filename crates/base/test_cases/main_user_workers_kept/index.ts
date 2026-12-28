// What a main does with the workers it has: asks for the one that is up, which
// makes none, and stops as many idle ones as it needs to, not all.

const POOL_KEYS = ["a", "b", "c"];

Deno.serve(async (req: Request) => {
  const { userWorkers } = EdgeRuntime;
  const use = async (worker: { fetch(req: Request): Promise<Response> }) => {
    const own = new Request(req.url);
    EdgeRuntime.applySupabaseTag(req, own);
    const res = await worker.fetch(own);
    await res.body?.cancel();
  };
  const create = (poolKey: string) =>
    userWorkers.create({
      servicePath: "./test_cases/empty-response",
      poolKey,
      memoryLimitMb: 150,
      workerTimeoutMs: 60 * 1000,
      noModuleCache: false,
      envVars: [],
      // Idle as soon as its request is over.
      context: { supervisor: { cleanupIdleGraceMs: 0 } },
    });
  const up = async () => {
    const found = await Promise.all(POOL_KEYS.map((it) => userWorkers.get(it)));
    return POOL_KEYS.filter((_, i) => found[i]);
  };

  const before = await up();
  const made = new Map<string, string>();
  for (const poolKey of POOL_KEYS) {
    const worker = await create(poolKey);
    made.set(poolKey, worker.key);
    await use(worker);
  }

  const again = await userWorkers.get("a");
  await use(again!);

  return Response.json({
    before,
    again: { same: again!.key === made.get("a"), reused: again!.reused },
    stoppedNone: await userWorkers.tryCleanupIdleWorkers(1000, 0),
    // "a" was used last, so it outlives the others.
    stoppedOne: await userWorkers.tryCleanupIdleWorkers(1000, 1),
    afterOne: await up(),
    stoppedAll: await userWorkers.tryCleanupIdleWorkers(1000),
    afterAll: await up(),
  });
});
