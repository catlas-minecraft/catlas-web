import { defineConfig } from "vite-plus";

export default defineConfig({
  staged: {
    "*": "vp check --fix",
  },
  lint: {
    ignorePatterns: [".opencode/"],
    options: { typeAware: true, typeCheck: true },
  },
});
