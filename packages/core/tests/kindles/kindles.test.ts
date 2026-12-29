import {expect, it} from 'vitest';
import {amazonStore} from '../../src/kindles/kindles';

it("opens the Kindle settings of the region's Amazon store", () => {
  expect(amazonStore('FR')).toEqual({
    name: 'amazon.fr',
    kindleSettingsUrl: 'https://www.amazon.fr/hz/mycd/myx#/home/settings/pdoc',
  });
  expect(amazonStore('GB').name).toBe('amazon.co.uk');
});

it('opens amazon.com for a region whose store has no Kindle page, or without a region', () => {
  expect(amazonStore('PL').name).toBe('amazon.com');
  expect(amazonStore(null).name).toBe('amazon.com');
});
