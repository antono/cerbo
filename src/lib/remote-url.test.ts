import { describe, expect, it } from 'vitest';
import { convertRemote, remoteKind, toHttps, toSsh } from './remote-url';

describe('remote URL kinds (change add-ssh-remotes)', () => {
  it('detects the kind of a typed or pasted URL', () => {
    expect(remoteKind('https://forge.example/u/notes.git')).toBe('https');
    expect(remoteKind('  http://127.0.0.1:137/vault.git ')).toBe('https');
    expect(remoteKind('git@forge.example:u/notes.git')).toBe('ssh');
    expect(remoteKind('ssh://git@forge.example:2222/u/notes.git')).toBe('ssh');
    expect(remoteKind('git+ssh://forge.example/u/notes.git')).toBe('ssh');
    for (const other of ['', '   ', '/srv/git/notes.git', 'notes:2024', 'forge.example/u/notes']) {
      expect(remoteKind(other), other).toBeNull();
    }
  });

  it('flips https to SSH and back', () => {
    expect(toSsh('https://forge.example/u/notes.git')).toBe('git@forge.example:u/notes.git');
    expect(toHttps('git@forge.example:u/notes.git')).toBe('https://forge.example/u/notes.git');
    expect(toHttps(toSsh('https://forge.example/u/notes.git'))).toBe('https://forge.example/u/notes.git');
  });

  it('drops the SSH user and port going to https', () => {
    expect(toHttps('ssh://git@forge.example:2222/u/notes.git')).toBe('https://forge.example/u/notes.git');
    expect(toHttps('ssh://forge.example/u/notes.git')).toBe('https://forge.example/u/notes.git');
    // The https port is an SSH one's no more: dropped too.
    expect(toSsh('https://forge.example:8443/u/notes.git')).toBe('git@forge.example:u/notes.git');
  });

  it('keeps IPv6 hosts bracketed', () => {
    expect(toSsh('https://[::1]/u/notes.git')).toBe('git@[::1]:u/notes.git');
    expect(toHttps('git@[::1]:u/notes.git')).toBe('https://[::1]/u/notes.git');
  });

  it('leaves a URL of the target kind, or of no known form, as it is', () => {
    expect(toSsh('git@forge.example:u/notes.git')).toBe('git@forge.example:u/notes.git');
    expect(toHttps('https://forge.example/u/notes.git')).toBe('https://forge.example/u/notes.git');
    expect(convertRemote('/srv/git/notes.git', 'ssh')).toBe('/srv/git/notes.git');
    expect(convertRemote('', 'https')).toBe('');
  });
});
