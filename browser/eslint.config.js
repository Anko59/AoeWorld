import js from "@eslint/js";
import tseslint from "typescript-eslint";

export default tseslint.config(
  { ignores: ["node_modules/**", "test-results/**"] },
  js.configs.recommended,
  ...tseslint.configs.strict,
  {
    // The common fixture records page and request failures.
    files: ["tests/**/*.ts"],
    rules: {
      "no-restricted-imports": [
        "error",
        {
          paths: [
            {
              name: "@playwright/test",
              importNames: ["test"],
              message:
                "Import `test` from server.js so the spec checks page and request errors.",
            },
          ],
        },
      ],
    },
  },
);
