// Sign on the Mac so the release key never enters the remote build workspace.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

const [directory, transport] = process.argv.slice(2);
const credentials = resolve(process.env.BEDUSSI_CREDENTIALS || 'expo/credentials.json');
const { keystore } = JSON.parse(readFileSync(credentials, 'utf8')).android;
const apk = join(directory, 'build.apk');
const jar = join(directory, 'apksigner.jar');

// Pin Android Build Tools 37.0.0 before running code from the builder locally.
const signer = execFileSync(transport, [
  '-T', '-o', 'ForwardAgent=no', 'homelab',
  'docker run --rm bedussi-android cat /opt/android/build-tools/37.0.0/lib/apksigner.jar',
], { maxBuffer: 16 * 1024 * 1024 });
if (createHash('sha256').update(signer).digest('hex') !==
    '2defad215d7ff52968a409cde528cdaef7918b115e276b8e3378ca7a178e4180') {
  throw new Error('Unexpected Android signing tool. Review the Homelab build image.');
}
writeFileSync(jar, signer);

execFileSync('java', [
  '-jar', jar, 'sign', '--ks', resolve(dirname(credentials), keystore.keystorePath),
  '--ks-key-alias', keystore.keyAlias, '--ks-pass', 'stdin', '--key-pass', 'stdin',
  '--v4-signing-enabled', 'false', apk,
], {
  input: [keystore.keystorePassword, keystore.keyPassword, ''].join('\n'),
  stdio: ['pipe', 'ignore', 'inherit'],
});
const report = execFileSync('java', ['-jar', jar, 'verify', '--print-certs', apk], { encoding: 'utf8' });
const certificate = 'cbb658a6255a483de516a923578dc685b25387eb078f87e8acb1af145636055e';
const fingerprints = [...report.matchAll(/certificate SHA-256 digest: ([a-f0-9]+)/g)];
if (!fingerprints.length || fingerprints.some(([, digest]) => digest !== certificate)) {
  throw new Error('The APK signer does not match the Bedussi release certificate.');
}
console.log('Verified the Bedussi release certificate.');
