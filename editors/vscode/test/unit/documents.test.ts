import { strict as assert } from "node:assert";
import { describe, it } from "node:test";

import { servedDocuments } from "../../src/documents";

describe("served documents", () => {
  it("are the files and library sources of the languages the server reads", () => {
    assert.deepEqual(servedDocuments(true), [
      { scheme: "kotlin-analyzer-library", language: "kotlin" },
      { scheme: "kotlin-analyzer-library", language: "java" },
      { scheme: "file", language: "kotlin" },
      { scheme: "file", language: "java" },
    ]);
    assert.deepEqual(servedDocuments(false), [
      { scheme: "kotlin-analyzer-library", language: "kotlin" },
      { scheme: "file", language: "kotlin" },
    ]);
  });
});
