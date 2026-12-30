Deno.serve(() => {
  console.log("captured by the user worker");
  return new Response("ok");
});
