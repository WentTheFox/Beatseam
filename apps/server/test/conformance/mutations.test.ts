import { defineMutationsConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineMutationsConformance(createTsBackend());
