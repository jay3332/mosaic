#include "items.h"

int Items::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : m_items.size();
}

QVariant Items::data(const QModelIndex &index, int role) const
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return {};
    const Item &item = m_items[index.row()];
    switch (role) {
    case TextRole: return item.text;
    case DoneRole: return item.done;
    }
    return {};
}

bool Items::setData(const QModelIndex &index, const QVariant &value, int role)
{
    if (!checkIndex(index, CheckIndexOption::IndexIsValid))
        return false;
    Item &item = m_items[index.row()];
    if (role == TextRole) {
        item.text = value.toString();
    } else if (role == DoneRole && item.done != value.toBool()) {
        item.done = value.toBool();
        m_done += item.done ? 1 : -1;
        emit changed();
    } else {
        return false;
    }
    emit dataChanged(index, index, {role});
    return true;
}

bool Items::removeRows(int row, int count, const QModelIndex &parent)
{
    if (parent.isValid() || row < 0 || count < 1 || row + count > m_items.size())
        return false;
    beginRemoveRows(parent, row, row + count - 1);
    for (int i = row; i < row + count; i++)
        m_done -= m_items[i].done;
    m_items.remove(row, count);
    endRemoveRows();
    emit changed();
    return true;
}

QHash<int, QByteArray> Items::roleNames() const
{
    return {{TextRole, "text"}, {DoneRole, "done"}};
}

void Items::add(const QString &text)
{
    const QString trimmed = text.trimmed();
    if (trimmed.isEmpty())
        return;
    beginInsertRows({}, m_items.size(), m_items.size());
    m_items.append({trimmed});
    endInsertRows();
    emit changed();
}

void Items::clearDone()
{
    for (int i = m_items.size() - 1; i >= 0; i--)
        if (m_items[i].done)
            removeRow(i);
}

void ShownItems::setFilter(Filter filter)
{
    if (m_filter == filter)
        return;
    m_filter = filter;
    invalidateFilter();
    emit filterChanged();
}

void ShownItems::save(int row, const QString &text)
{
    const QString trimmed = text.trimmed();
    if (trimmed.isEmpty())
        removeRow(row);
    else
        setData(index(row, 0), trimmed, Items::TextRole);
}

bool ShownItems::filterAcceptsRow(int row, const QModelIndex &parent) const
{
    if (m_filter == All)
        return true;
    return sourceModel()->index(row, 0, parent).data(Items::DoneRole).toBool() == (m_filter == Done);
}
