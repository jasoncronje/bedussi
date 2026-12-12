// Sign on the Mac so the release key never enters the remote build workspace.
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const [directory, transport] = process.argv.slice(2);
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

const fields = ['keystoreBase64', 'keystorePassword', 'keyAlias', 'keyPassword'];
const result = execFileSync(join(homedir(), '.local/bin/op-agents'), [
  'item', 'get', 'gkfltam6732a4ma4wyj5b2vn2e', '--vault', 'Agents',
  '--fields', fields.map(field => 'label=' + field).join(','), '--reveal', '--format=json',
], { encoding: 'utf8' });
const keystore = Object.fromEntries(JSON.parse(result).map(field => [field.label, field.value]));
if (fields.some(field => !keystore[field])) {
  throw new Error('The Bedussi Android Signing item in 1Password is incomplete.');
}

// apksigner reads the keystore from a separate pipe and both passwords from stdin.
const signing = spawn('java', [
  '-jar', jar, 'sign', '--ks', '/dev/fd/3',
  '--ks-key-alias', keystore.keyAlias, '--ks-pass', 'stdin', '--key-pass', 'stdin',
  '--v4-signing-enabled', 'false', apk,
], { stdio: ['pipe', 'ignore', 'inherit', 'pipe'] });
signing.stdio[3].end(Buffer.from(keystore.keystoreBase64, 'base64'));
signing.stdin.end([keystore.keystorePassword, keystore.keyPassword, ''].join('\n'));
const [status] = await once(signing, 'close');
if (status !== 0) throw new Error('Android APK signing failed.');
const report = execFileSync('java', ['-jar', jar, 'verify', '--print-certs', apk], { encoding: 'utf8' });
const certificate = 'cbb658a6255a483de516a923578dc685b25387eb078f87e8acb1af145636055e';
const fingerprints = [...report.matchAll(/certificate SHA-256 digest: ([a-f0-9]+)/g)];
if (!fingerprints.length || fingerprints.some(([, digest]) => digest !== certificate)) {
  throw new Error('The APK signer does not match the Bedussi release certificate.');
}
console.log('Verified the Bedussi release certificate.');
