import '@testing-library/jest-dom/vitest';
import { cleanup } from '@testing-library/react';
import { afterEach } from 'vitest';

// Vitest has no global afterEach, so Testing Library's auto-cleanup does not
// run by itself. Without this, every render accumulates in the same document
// and later tests fail with "found multiple elements".
afterEach(cleanup);
