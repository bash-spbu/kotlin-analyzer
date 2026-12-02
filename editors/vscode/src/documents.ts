// The documents the server serves: the files of the languages it reads, and
// the library sources it hands out as documents of its own scheme (read
// with `workspace/textDocumentContent`, docs/spec/lsp.md).

/** The scheme of library source documents; the server names it too. */
export const LIBRARY_SCHEME = "kotlin-analyzer-library";

export interface LanguageDocuments {
  scheme: string;
  language: string;
}

/** Kotlin, and Java when `javaEnabled`: as files and as library sources. */
export function servedDocuments(javaEnabled: boolean): LanguageDocuments[] {
  const languages = javaEnabled ? ["kotlin", "java"] : ["kotlin"];
  return [LIBRARY_SCHEME, "file"].flatMap((scheme) =>
    languages.map((language) => ({ scheme, language })),
  );
}
