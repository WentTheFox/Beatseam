import { defineLibraryConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineLibraryConformance(createTsBackend());
