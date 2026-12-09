import { describe, it, expect, vi, beforeEach } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { FirmwareService, getAssetForBoard } from './FirmwareService';
import {
  createMockGitHubRelease,
  createMockGitHubAsset,
  createMockRelease,
  createMockCachedMetadata,
} from '@/test/factories';
import { mockConsole } from '@/test/setup';
import type { FirmwareRelease } from '@/types';

// Note: Tauri API is mocked in test/setup.ts

const makeRelease = (assetNames: string[]): FirmwareRelease => ({
  version: '2.0.0',
  tagName: 'v2.0.0',
  releaseNotes: '',
  publishedAt: new Date('2026-01-01'),
  downloadUrl: '',
  assets: assetNames.map((name) => ({
    name,
    downloadUrl: `https://example.com/${name}`,
    size: 1024,
  })),
});

describe('getAssetForBoard', () => {
  it('selects the nRF asset for nrf52 when both assets are present', () => {
    const release = makeRelease([
      'BlueBuzzah-Firmware-v2.0.0-abc1234.zip',
      'BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
    ]);

    const asset = getAssetForBoard(release, 'nrf52');

    expect(asset?.name).toBe('BlueBuzzah-Firmware-v2.0.0-abc1234.zip');
  });

  it('never selects the v3 asset for nrf52', () => {
    const release = makeRelease([
      'BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
    ]);

    expect(getAssetForBoard(release, 'nrf52')).toBeNull();
  });

  it('selects the v3 asset for esp32s3 when both assets are present', () => {
    const release = makeRelease([
      'BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
      'BlueBuzzah-Firmware-v2.0.0-abc1234.zip',
    ]);

    const asset = getAssetForBoard(release, 'esp32s3');

    expect(asset?.name).toBe('BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip');
  });

  it('returns null for esp32s3 when the release predates v3 support', () => {
    const release = makeRelease(['BlueBuzzah-Firmware-v1.9.0-def5678.zip']);

    expect(getAssetForBoard(release, 'esp32s3')).toBeNull();
  });

  it('ignores non-zip assets', () => {
    const release = makeRelease([
      'BlueBuzzah-Firmware-v2.0.0-abc1234.zip.sha256',
    ]);

    expect(getAssetForBoard(release, 'nrf52')).toBeNull();
  });
});

describe('FirmwareService', () => {
  let service: FirmwareService;

  beforeEach(() => {
    service = new FirmwareService();
    vi.resetAllMocks();
  });

  describe('fetchReleases', () => {
    // Node's own localStorage global hides jsdom's and is unusable without a file.
    beforeEach(() => {
      const items = new Map<string, string>();
      vi.stubGlobal('localStorage', {
        getItem: (k: string) => items.get(k) ?? null,
        setItem: (k: string, v: string) => void items.set(k, v),
      });
      // An empty cache index unless a test queues its own.
      vi.mocked(invoke).mockResolvedValue({});
    });

    it('returns parsed releases from GitHub API', async () => {
      const mockGitHubReleases = [
        createMockGitHubRelease({ name: '1.0.0', tag_name: 'v1.0.0' }),
        createMockGitHubRelease({ name: '0.9.0', tag_name: 'v0.9.0' }),
      ];

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve(mockGitHubReleases),
      } as Response);

      // Mock verify_and_clean_cache and get_cache_index
      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce({}); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases).toHaveLength(2);
      expect(releases[0].version).toBe('1.0.0');
      expect(releases[1].version).toBe('0.9.0');
    });

    it('maps GitHub release to FirmwareRelease type', async () => {
      const mockGitHubRelease = createMockGitHubRelease({
        name: '2.0.0',
        tag_name: 'v2.0.0',
        body: 'New features',
        published_at: '2024-06-01T00:00:00Z',
        assets: [
          createMockGitHubAsset({
            name: 'firmware.zip',
            browser_download_url: 'https://test.com/firmware.zip',
            size: 5000,
          }),
        ],
      });

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([mockGitHubRelease]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce({}); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases[0]).toMatchObject({
        version: '2.0.0',
        tagName: 'v2.0.0',
        releaseNotes: 'New features',
        assets: expect.arrayContaining([
          expect.objectContaining({
            name: 'firmware.zip',
            downloadUrl: 'https://test.com/firmware.zip',
            size: 5000,
          }),
        ]),
      });
      expect(releases[0].publishedAt).toBeInstanceOf(Date);
    });

    it('handles empty releases array', async () => {
      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce({}); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases).toEqual([]);
    });

    it('handles API error (network failure)', async () => {
      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache

      vi.mocked(global.fetch).mockRejectedValueOnce(new Error('Network error'));

      await expect(service.fetchReleases()).rejects.toThrow('Failed to fetch firmware releases');
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to fetch releases:',
        expect.any(Error)
      );
    });

    it('handles API error (non-ok response)', async () => {
      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: false,
        statusText: 'Not Found',
      } as Response);

      await expect(service.fetchReleases()).rejects.toThrow('GitHub API error');
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to fetch releases:',
        expect.any(Error)
      );
    });

    it('handles rate limiting response (429)', async () => {
      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: false,
        statusText: 'Too Many Requests',
        status: 429,
        headers: new Headers(),
      } as Response);

      await expect(service.fetchReleases()).rejects.toThrow('GitHub API rate limit exceeded. Try again later.');
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to fetch releases:',
        expect.any(Error)
      );
    });

    it('handles 403 rate limit with X-RateLimit-Reset header', async () => {
      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache

      const resetTimestamp = Math.floor(Date.now() / 1000) + 300; // 5 minutes from now
      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: false,
        status: 403,
        statusText: 'Forbidden',
        headers: new Headers({
          'X-RateLimit-Reset': String(resetTimestamp),
        }),
      } as Response);

      await expect(service.fetchReleases()).rejects.toThrow(/GitHub API rate limit exceeded.*minute/);
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to fetch releases:',
        expect.any(Error)
      );
    });

    it('handles 403 rate limit without reset header', async () => {
      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: false,
        status: 403,
        statusText: 'Forbidden',
        headers: new Headers(),
      } as Response);

      await expect(service.fetchReleases()).rejects.toThrow('GitHub API rate limit exceeded. Try again later.');
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to fetch releases:',
        expect.any(Error)
      );
    });

    describe('saved release list', () => {
      const ok = (releases: unknown[]) =>
        ({ ok: true, json: () => Promise.resolve(releases) }) as Response;
      const rateLimited = { ok: false, status: 403, statusText: 'Forbidden', headers: new Headers() } as Response;
      const list = [createMockGitHubRelease({ name: '1.0.0', tag_name: 'v1.0.0' })];

      beforeEach(() => {
        vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === 'get_cache_index' ? {} : []));
      });

      it('reuses the saved list without asking GitHub again', async () => {
        vi.mocked(global.fetch).mockResolvedValueOnce(ok(list));

        await service.fetchReleases();
        const releases = await service.fetchReleases();

        expect(global.fetch).toHaveBeenCalledTimes(1);
        expect(releases.map((r) => r.version)).toEqual(['1.0.0']);
        expect(service.listMayBeOutdated).toBe(false);
      });

      it('asks GitHub again when forced, or once the saved list is old', async () => {
        vi.mocked(global.fetch).mockResolvedValue(ok(list));

        await service.fetchReleases();
        await service.fetchReleases(true);
        expect(global.fetch).toHaveBeenCalledTimes(2);

        const now = Date.now();
        vi.spyOn(Date, 'now').mockReturnValue(now + 11 * 60_000);
        await service.fetchReleases();
        expect(global.fetch).toHaveBeenCalledTimes(3);
        vi.mocked(Date.now).mockRestore();
      });

      it('falls back to the saved list when GitHub refuses', async () => {
        vi.mocked(global.fetch).mockResolvedValueOnce(ok(list)).mockResolvedValueOnce(rateLimited);

        await service.fetchReleases();
        const releases = await service.fetchReleases(true);

        expect(releases.map((r) => r.version)).toEqual(['1.0.0']);
        expect(service.listMayBeOutdated).toBe(true);
      });

      it('shows downloaded firmware when GitHub refuses and nothing is saved', async () => {
        vi.mocked(global.fetch).mockResolvedValueOnce(rateLimited);
        vi.mocked(invoke).mockImplementation(async (cmd) =>
          cmd === 'get_cache_index'
            ? { '0.9.0::nrf52': createMockCachedMetadata({ version: '0.9.0', board: 'nrf52' }) }
            : []
        );

        const releases = await service.fetchReleases();

        expect(releases.map((r) => r.version)).toEqual(['0.9.0']);
        expect(service.listMayBeOutdated).toBe(true);
      });
    });

    it('handles fetch timeout via AbortController', async () => {
      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache

      const abortError = new DOMException('The operation was aborted.', 'AbortError');
      vi.mocked(global.fetch).mockRejectedValueOnce(abortError);

      await expect(service.fetchReleases()).rejects.toThrow('Request timed out while fetching firmware releases');
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to fetch releases:',
        expect.any(Error)
      );
    });

    it('sorts releases by date (newest first)', async () => {
      const oldRelease = createMockGitHubRelease({
        name: '0.5.0',
        published_at: '2023-01-01T00:00:00Z',
      });
      const newRelease = createMockGitHubRelease({
        name: '2.0.0',
        published_at: '2024-12-01T00:00:00Z',
      });
      const midRelease = createMockGitHubRelease({
        name: '1.0.0',
        published_at: '2024-06-01T00:00:00Z',
      });

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([oldRelease, newRelease, midRelease]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce({}); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases[0].version).toBe('2.0.0');
      expect(releases[1].version).toBe('1.0.0');
      expect(releases[2].version).toBe('0.5.0');
    });

    it('marks releases that are cached', async () => {
      const mockGitHubRelease = createMockGitHubRelease({
        name: '1.0.0',
        tag_name: 'v1.0.0',
      });

      const mockCacheIndex = {
        '1.0.0': createMockCachedMetadata({ version: '1.0.0' }),
      };

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([mockGitHubRelease]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce(mockCacheIndex); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases[0].isCached).toBe(true);
      expect(releases[0].cachedMetadata).toBeDefined();
    });

    it('includes cached-only releases not in GitHub response', async () => {
      const mockGitHubRelease = createMockGitHubRelease({
        name: '2.0.0',
        tag_name: 'v2.0.0',
      });

      const mockCacheIndex = {
        '1.0.0': createMockCachedMetadata({
          version: '1.0.0',
          published_at: '2024-01-01T00:00:00Z',
        }),
      };

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([mockGitHubRelease]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce(mockCacheIndex); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases).toHaveLength(2);
      expect(releases.find((r) => r.version === '1.0.0')).toBeDefined();
      expect(releases.find((r) => r.version === '1.0.0')?.isCached).toBe(true);
    });

    it('marks a release cached when any board entry exists and collects cachedEntries', async () => {
      const mockGitHubRelease = createMockGitHubRelease({
        name: '2.0.0',
        tag_name: 'v2.0.0',
        assets: [
          createMockGitHubAsset({
            name: 'BlueBuzzah-Firmware-v2.0.0-abc1234.zip',
          }),
          createMockGitHubAsset({
            name: 'BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
          }),
        ],
      });

      const mockCacheIndex = {
        '2.0.0::nrf52': createMockCachedMetadata({
          version: '2.0.0',
          board: 'nrf52',
        }),
        '2.0.0::esp32s3': createMockCachedMetadata({
          version: '2.0.0',
          board: 'esp32s3',
        }),
      };

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([mockGitHubRelease]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce(mockCacheIndex); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases[0].isCached).toBe(true);
      expect(releases[0].cachedEntries).toHaveLength(2);
    });

    it('synthesizes one cached-only release per version across boards', async () => {
      const mockCacheIndex = {
        '2.0.0::nrf52': createMockCachedMetadata({
          version: '2.0.0',
          board: 'nrf52',
        }),
        '2.0.0::esp32s3': createMockCachedMetadata({
          version: '2.0.0',
          board: 'esp32s3',
        }),
      };

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce(mockCacheIndex); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases).toHaveLength(1);
      expect(releases[0].version).toBe('2.0.0');
      expect(releases[0].cachedEntries).toHaveLength(2);
    });

    it('sorts cached entries deterministically with nrf52 first regardless of cache index order', async () => {
      const mockGitHubRelease = createMockGitHubRelease({
        name: '2.0.0',
        tag_name: 'v2.0.0',
        assets: [
          createMockGitHubAsset({
            name: 'BlueBuzzah-Firmware-v2.0.0-abc1234.zip',
          }),
          createMockGitHubAsset({
            name: 'BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
          }),
        ],
      });

      // esp32s3 entry appears before nrf52 in the cache index for this version.
      const mockCacheIndex = {
        '2.0.0::esp32s3': createMockCachedMetadata({
          version: '2.0.0',
          board: 'esp32s3',
        }),
        '2.0.0::nrf52': createMockCachedMetadata({
          version: '2.0.0',
          board: 'nrf52',
        }),
      };

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([mockGitHubRelease]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce(mockCacheIndex); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases[0].cachedEntries?.[0].board).toBe('nrf52');
      expect(releases[0].cachedMetadata?.board).toBe('nrf52');
    });

    it('uses release name as version, falls back to tag_name', async () => {
      const releaseWithName = createMockGitHubRelease({
        name: 'Release Name',
        tag_name: 'v1.0.0',
      });
      const releaseWithoutName = createMockGitHubRelease({
        name: '',
        tag_name: 'v0.9.0',
      });

      vi.mocked(global.fetch).mockResolvedValueOnce({
        ok: true,
        json: () => Promise.resolve([releaseWithName, releaseWithoutName]),
      } as Response);

      vi.mocked(invoke).mockResolvedValueOnce([]); // verify_and_clean_cache
      vi.mocked(invoke).mockResolvedValueOnce({}); // get_cache_index

      const releases = await service.fetchReleases();

      expect(releases.find((r) => r.version === 'Release Name')).toBeDefined();
      expect(releases.find((r) => r.version === 'v0.9.0')).toBeDefined();
    });
  });

  describe('downloadFirmware', () => {
    it('calls invoke with correct command and params', async () => {
      const release = createMockRelease({
        version: '1.0.0',
        tagName: 'v1.0.0',
        releaseNotes: 'Test notes',
        publishedAt: new Date('2024-01-15'),
        assets: [
          {
            name: 'BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            downloadUrl: 'https://test.com/BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            size: 1000,
          },
        ],
      });

      vi.mocked(invoke)
        .mockResolvedValueOnce(null) // get_cached_firmware
        .mockResolvedValueOnce('/cache/firmware/v1.0.0'); // download_firmware

      await service.downloadFirmware(release);

      expect(invoke).toHaveBeenCalledWith('download_firmware', {
        url: 'https://test.com/BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
        version: '1.0.0',
        board: 'nrf52',
        tagName: 'v1.0.0',
        publishedAt: expect.any(String),
        releaseNotes: 'Test notes',
      });
    });

    it('passes board through to download_firmware invoke args', async () => {
      const dualAssetRelease = createMockRelease({
        version: '2.0.0',
        tagName: 'v2.0.0',
        assets: [
          {
            name: 'BlueBuzzah-Firmware-v2.0.0-abc1234.zip',
            downloadUrl: 'https://example.com/BlueBuzzah-Firmware-v2.0.0-abc1234.zip',
            size: 1000,
          },
          {
            name: 'BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
            downloadUrl: 'https://example.com/BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
            size: 1000,
          },
        ],
      });

      vi.mocked(invoke)
        .mockResolvedValueOnce(null) // get_cached_firmware
        .mockResolvedValueOnce('/tmp/fw.zip'); // download_firmware

      await service.downloadFirmware(dualAssetRelease, 'esp32s3');

      expect(invoke).toHaveBeenCalledWith('download_firmware', {
        url: 'https://example.com/BlueBuzzah-Firmware-v3-v2.0.0-abc1234.zip',
        version: '2.0.0',
        board: 'esp32s3',
        tagName: 'v2.0.0',
        publishedAt: expect.any(String),
        releaseNotes: expect.any(String),
      });
    });

    it('returns local path on success', async () => {
      const release = createMockRelease({
        assets: [
          {
            name: 'BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            downloadUrl: 'https://test.com/BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            size: 1000,
          },
        ],
      });

      vi.mocked(invoke)
        .mockResolvedValueOnce(null) // get_cached_firmware
        .mockResolvedValueOnce('/cache/firmware/v1.0.0'); // download_firmware

      const result = await service.downloadFirmware(release);

      expect(result).toEqual({
        version: '1.0.0',
        localPath: '/cache/firmware/v1.0.0',
        board: 'nrf52',
      });
    });

    it('returns cached path when firmware is already cached', async () => {
      const release = createMockRelease({ version: '1.0.0' });

      vi.mocked(invoke).mockResolvedValueOnce('/cache/firmware/v1.0.0'); // get_cached_firmware returns path

      const result = await service.downloadFirmware(release);

      expect(result.localPath).toBe('/cache/firmware/v1.0.0');
      expect(result.board).toBe('nrf52');
      // Should only call get_cached_firmware, not download_firmware
      expect(invoke).toHaveBeenCalledTimes(1);
    });

    it('handles download failure', async () => {
      const release = createMockRelease({
        assets: [
          {
            name: 'BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            downloadUrl: 'https://test.com/BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            size: 1000,
          },
        ],
      });

      vi.mocked(invoke)
        .mockResolvedValueOnce(null) // get_cached_firmware
        .mockRejectedValueOnce(new Error('Download failed')); // download_firmware

      await expect(service.downloadFirmware(release)).rejects.toThrow(
        'Failed to download firmware'
      );
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to download firmware:',
        expect.any(Error)
      );
    });

    it('throws error if no zip asset found', async () => {
      const release = createMockRelease({
        assets: [{ name: 'readme.md', downloadUrl: 'https://test.com/readme', size: 100 }],
      });

      vi.mocked(invoke).mockResolvedValueOnce(null); // get_cached_firmware

      await expect(service.downloadFirmware(release)).rejects.toThrow(
        'No v2 (nRF52840) firmware asset found in this release.'
      );
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to download firmware:',
        expect.any(Error)
      );
    });

    it('throws a cache-specific error for cached-only releases with no cache entry for the requested board', async () => {
      const cachedOnlyRelease = createMockRelease({
        version: '3.0.0',
        assets: [
          {
            name: `3.0.0.zip`,
            downloadUrl: '',
            size: 1000,
          },
        ],
      });

      vi.mocked(invoke).mockResolvedValueOnce(null); // get_cached_firmware -> no cache entry for esp32s3

      await expect(
        service.downloadFirmware(cachedOnlyRelease, 'esp32s3')
      ).rejects.toThrow(/only available from the local cache/);
    });

    it('handles network timeout', async () => {
      const release = createMockRelease({
        assets: [
          {
            name: 'BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            downloadUrl: 'https://test.com/BlueBuzzah-Firmware-v1.0.0-abc1234.zip',
            size: 1000,
          },
        ],
      });

      vi.mocked(invoke)
        .mockResolvedValueOnce(null) // get_cached_firmware
        .mockRejectedValueOnce(new Error('Network timeout')); // download_firmware

      await expect(service.downloadFirmware(release)).rejects.toThrow(
        'Failed to download firmware: Network timeout'
      );
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to download firmware:',
        expect.any(Error)
      );
    });
  });

  describe('getCachedFirmware', () => {
    it('returns cached path when available', async () => {
      vi.mocked(invoke).mockResolvedValueOnce('/cache/firmware/v1.0.0');

      const result = await service.getCachedFirmware('1.0.0', 'nrf52');

      expect(result).toBe('/cache/firmware/v1.0.0');
      expect(invoke).toHaveBeenCalledWith('get_cached_firmware', { version: '1.0.0', board: 'nrf52' });
    });

    it('returns null when not cached', async () => {
      vi.mocked(invoke).mockResolvedValueOnce(null);

      const result = await service.getCachedFirmware('1.0.0', 'nrf52');

      expect(result).toBeNull();
    });

    it('returns null on cache read error', async () => {
      vi.mocked(invoke).mockRejectedValueOnce(new Error('Cache read failed'));

      const result = await service.getCachedFirmware('1.0.0', 'nrf52');

      expect(result).toBeNull();
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to check cached firmware:',
        expect.any(Error)
      );
    });
  });

  describe('getCacheIndex', () => {
    it('returns cache index', async () => {
      const mockIndex = {
        '1.0.0': createMockCachedMetadata({ version: '1.0.0' }),
        '2.0.0': createMockCachedMetadata({ version: '2.0.0' }),
      };

      vi.mocked(invoke).mockResolvedValueOnce(mockIndex);

      const result = await service.getCacheIndex();

      expect(result).toEqual(mockIndex);
      expect(invoke).toHaveBeenCalledWith('get_cache_index');
    });

    it('returns empty object on error', async () => {
      vi.mocked(invoke).mockRejectedValueOnce(new Error('Failed'));

      const result = await service.getCacheIndex();

      expect(result).toEqual({});
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to get cache index:',
        expect.any(Error)
      );
    });
  });

  describe('deleteCachedFirmware', () => {
    it('calls delete_cached_firmware command', async () => {
      vi.mocked(invoke).mockResolvedValueOnce(undefined);

      await service.deleteCachedFirmware('1.0.0', 'nrf52');

      expect(invoke).toHaveBeenCalledWith('delete_cached_firmware', { version: '1.0.0', board: 'nrf52' });
    });

    it('throws error on failure', async () => {
      vi.mocked(invoke).mockRejectedValueOnce(new Error('Delete failed'));

      await expect(service.deleteCachedFirmware('1.0.0', 'nrf52')).rejects.toThrow(
        'Failed to delete cached firmware'
      );
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to delete cached firmware:',
        expect.any(Error)
      );
    });
  });

  describe('clearAllCache', () => {
    it('calls clear_all_cache command', async () => {
      vi.mocked(invoke).mockResolvedValueOnce(undefined);

      await service.clearAllCache();

      expect(invoke).toHaveBeenCalledWith('clear_all_cache');
    });

    it('throws error on failure', async () => {
      vi.mocked(invoke).mockRejectedValueOnce(new Error('Clear failed'));

      await expect(service.clearAllCache()).rejects.toThrow('Failed to clear cache');
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to clear cache:',
        expect.any(Error)
      );
    });
  });

  describe('verifyCachedFirmware', () => {
    it('returns true when firmware is valid', async () => {
      vi.mocked(invoke).mockResolvedValueOnce(true);

      const result = await service.verifyCachedFirmware('1.0.0', 'nrf52');

      expect(result).toBe(true);
      expect(invoke).toHaveBeenCalledWith('verify_cached_firmware', { version: '1.0.0', board: 'nrf52' });
    });

    it('returns false when firmware is invalid', async () => {
      vi.mocked(invoke).mockResolvedValueOnce(false);

      const result = await service.verifyCachedFirmware('1.0.0', 'nrf52');

      expect(result).toBe(false);
    });

    it('returns false on error', async () => {
      vi.mocked(invoke).mockRejectedValueOnce(new Error('Verify failed'));

      const result = await service.verifyCachedFirmware('1.0.0', 'nrf52');

      expect(result).toBe(false);
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to verify cached firmware:',
        expect.any(Error)
      );
    });
  });

  describe('verifyAndCleanCache', () => {
    it('returns removed versions', async () => {
      vi.mocked(invoke).mockResolvedValueOnce(['1.0.0', '2.0.0']);

      const result = await service.verifyAndCleanCache();

      expect(result).toEqual(['1.0.0', '2.0.0']);
      expect(invoke).toHaveBeenCalledWith('verify_and_clean_cache');
    });

    it('returns empty array on success with no removals', async () => {
      vi.mocked(invoke).mockResolvedValueOnce([]);

      const result = await service.verifyAndCleanCache();

      expect(result).toEqual([]);
    });

    it('returns empty array on error', async () => {
      vi.mocked(invoke).mockRejectedValueOnce(new Error('Failed'));

      const result = await service.verifyAndCleanCache();

      expect(result).toEqual([]);
      expect(mockConsole.error).toHaveBeenCalledWith(
        'Failed to verify and clean cache:',
        expect.any(Error)
      );
    });
  });
});
