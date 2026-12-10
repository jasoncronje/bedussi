// Metro config: the default Expo config, plus @bedussi/hub-client, which
// lives outside this project (../hub-client, linked by `file:`) and ships
// TypeScript sources that import each other as `./x.js` (ESM style).
const path = require("path");
const { getDefaultConfig } = require("expo/metro-config");

const projectRoot = __dirname;
const hubClientRoot = path.resolve(projectRoot, "../hub-client");

const config = getDefaultConfig(projectRoot);

// Watch the hub client's sources, so edits there reload the app.
config.watchFolders = [...(config.watchFolders ?? []), hubClientRoot];

// The hub client's own node_modules (vitest, typescript) are dev tools only.
const escape = (p) => p.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const hubClientDevDeps = new RegExp(`^${escape(path.join(hubClientRoot, "node_modules"))}(/.*)?$`);
const blockList = config.resolver.blockList;
config.resolver.blockList = [
  ...(Array.isArray(blockList) ? blockList : blockList ? [blockList] : []),
  hubClientDevDeps,
];

// Packages the hub client imports resolve from this project.
config.resolver.nodeModulesPaths = [
  ...(config.resolver.nodeModulesPaths ?? []),
  path.join(projectRoot, "node_modules"),
];

// `./errors.js` in a TypeScript file means `./errors.ts`. Try the request
// as written first, then without `.js`, so Metro picks .ts/.tsx.
const upstreamResolve = config.resolver.resolveRequest;
config.resolver.resolveRequest = (context, moduleName, platform) => {
  const resolve = upstreamResolve ?? context.resolveRequest;
  if (moduleName.startsWith(".") && moduleName.endsWith(".js") && /\.tsx?$/.test(context.originModulePath)) {
    try {
      return resolve(context, moduleName, platform);
    } catch {
      return resolve(context, moduleName.slice(0, -3), platform);
    }
  }
  return resolve(context, moduleName, platform);
};

module.exports = config;
