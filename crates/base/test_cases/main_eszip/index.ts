import { brotliCompressSync } from "node:zlib";

console.log("main function started");

// An eszip as the bundler stores it: compressed, behind a marker.
function stored(eszip: Uint8Array): Uint8Array {
  const compressed = brotliCompressSync(eszip);
  const marker = new TextEncoder().encode("EZBR");
  const bytes = new Uint8Array(marker.length + compressed.length);
  bytes.set(marker);
  bytes.set(compressed, marker.length);
  return bytes;
}

Deno.serve(async (req: Request) => {
  console.log(req.url);
  const url = new URL(req.url);
  const { pathname } = url;
  const path_parts = pathname.split("/");
  const service_name = path_parts[1];
  const eszip = new Uint8Array(await req.arrayBuffer());
  const maybeEszip = req.headers.has("x-stored") ? stored(eszip) : eszip;

  if (!service_name || service_name === "") {
    const error = { msg: "missing function name in request" };
    return new Response(
      JSON.stringify(error),
      { status: 400, headers: { "Content-Type": "application/json" } },
    );
  }

  const servicePath = `./test_cases/${service_name}`;
  console.error(`serving the request with ${servicePath}`);

  const createWorker = async () => {
    const memoryLimitMb = 150;
    const workerTimeoutMs = 10 * 60 * 1000;
    const cpuTimeSoftLimitMs = 10 * 60 * 1000;
    const cpuTimeHardLimitMs = 10 * 60 * 1000;
    const noModuleCache = true;
    const envVarsObj = Deno.env.toObject();
    const envVars = Object.keys(envVarsObj).map((k) => [k, envVarsObj[k]]);

    const worker = await EdgeRuntime.userWorkers.create({
      servicePath,
      memoryLimitMb,
      workerTimeoutMs,
      cpuTimeSoftLimitMs,
      cpuTimeHardLimitMs,
      noModuleCache,
      envVars,
      maybeEszip,
    });

    // The worker has the eszip by now, whatever becomes of this buffer.
    maybeEszip.fill(0);
    return worker;
  };

  const callWorker = async () => {
    try {
      const worker = await createWorker();
      return await worker.fetch(req);
    } catch (e) {
      console.error(e);

      // if (e instanceof Deno.errors.WorkerRequestCancelled) {
      // 	return await callWorker();
      // }

      const error = { msg: e.toString() };
      return new Response(
        JSON.stringify(error),
        { status: 500, headers: { "Content-Type": "application/json" } },
      );
    }
  };

  return callWorker();
});
