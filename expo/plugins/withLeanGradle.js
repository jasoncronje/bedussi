// EAS's free Android builder (4 vCPUs, 16 GB) kills the Gradle daemon while
// compiling Skia, reanimated and worklets in parallel. Fewer workers and a
// bigger, bounded heap keep the build inside the machine's memory.
const { withGradleProperties } = require('expo/config-plugins');

const PROPS = {
  'org.gradle.workers.max': '2',
  'org.gradle.jvmargs': '-Xmx4g -XX:MaxMetaspaceSize=1g -XX:+HeapDumpOnOutOfMemoryError',
  'kotlin.daemon.jvmargs': '-Xmx2g',
  'org.gradle.parallel': 'false',
};

module.exports = function withLeanGradle(config) {
  return withGradleProperties(config, (cfg) => {
    for (const [key, value] of Object.entries(PROPS)) {
      cfg.modResults = cfg.modResults.filter((p) => !(p.type === 'property' && p.key === key));
      cfg.modResults.push({ type: 'property', key, value });
    }
    return cfg;
  });
};
