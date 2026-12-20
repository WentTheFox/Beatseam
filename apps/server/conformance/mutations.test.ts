import { defineMutationsConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineMutationsConformance(createRustBackend());
