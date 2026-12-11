import { AddDownloadDialog } from './AddDownloadDialog';
import { AddMediaDialog } from './AddMediaDialog';
import { BatchIoDialog } from './BatchIoDialog';
import { BatchSaveDirDialog } from './BatchSaveDirDialog';
import { ClipboardImportDialog } from './ClipboardImportDialog';
import { DeleteTasksDialog } from './DeleteTasksDialog';
import { DuplicateUrlModal } from './DuplicateUrlModal';
import { TaskPropertiesDialog } from './TaskPropertiesDialog';

export function DialogHost() {
  return (
    <>
      <AddDownloadDialog />
      <AddMediaDialog />
      <BatchIoDialog />
      <TaskPropertiesDialog />
      <ClipboardImportDialog />
      <BatchSaveDirDialog />
      <DeleteTasksDialog />
      <DuplicateUrlModal />
    </>
  );
}
