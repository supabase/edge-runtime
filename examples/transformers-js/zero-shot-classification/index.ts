// https://huggingface.co/tasks/zero-shot-classification

import {
  env,
  pipeline,
} from "https://cdn.jsdelivr.net/npm/@huggingface/transformers@3.8.1";
import SampleInput from "./sample_input.json" with { type: "json" };

// Ensure we do not use local models
env.useBrowserCache = false;
env.allowLocalModels = false;

const pipe = await pipeline("zero-shot-classification");

type Payload = {
  input: string;
  labels: string[];
};

Deno.serve(async (req: Request) => {
  //const { input, labels } = await req.json() as Payload;
  const { input, labels } = SampleInput;

  const output = await pipe(input, labels);

  // use '__snapshot__' to assert results
  return Response.json(output);
});
